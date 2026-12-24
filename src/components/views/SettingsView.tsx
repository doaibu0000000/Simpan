import {
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  useCallback,
  useEffect,
  useId,
  useMemo,
  useState,
} from "react";
import { useToast, type ThemeMode } from "../../hooks";
import { buildDiagnosticsReport } from "../../lib/diagnostics";
import {
  checkDependencies,
  checkYtDlpUpdateStatus,
  getAppSettings,
  getDefaultDownloadDir,
  isTauriRuntime,
  pickDownloadDirectory,
  resetAppSettings,
  revealInFolder,
  runYtDlpUpdate,
  updateAppSettings,
  validateDownloadDir,
} from "../../lib/tauri";
import type {
  AppSettings,
  AudioQuality,
  DownloadQualityPreset,
  SubtitleDownloadMode,
  YtDlpUpdateActionResult,
  YtDlpUpdateStatus,
} from "../../types";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  ClipboardIcon,
  CloseIcon,
  CopyIcon,
  ExternalLinkIcon,
  FolderIcon,
  GaugeIcon,
  GlobeIcon,
  InfoCircleIcon,
  MonitorIcon,
  MoonIcon,
  MusicIcon,
  RefreshIcon,
  SaveIcon,
  SettingsIcon,
  SlidersIcon,
  SubtitlesIcon,
  SunIcon,
  TerminalIcon,
} from "../Icons";

export interface SettingsViewProps {
  /** Tema aktif yang sedang diterapkan di root dokumen. */
  activeTheme: ThemeMode;
  /** Menerapkan pilihan tema (`dark` | `light` | `null` ikut sistem) secara langsung. */
  onApplyThemePreference?: (theme: "dark" | "light" | null) => void;
  /** Callback saat pengaturan berhasil dimuat, disimpan, atau direset. */
  onSettingsChanged?: (settings: AppSettings) => void;
  /** Sinkronisasi live ketika detektor clipboard diubah dari toggle cepat di header. */
  externalClipboardWatcherEnabled?: boolean;
}

const DEFAULT_OUTPUT_TEMPLATE = "%(title).120B [%(id)s].%(ext)s";
const DEFAULT_SUBTITLE_LANG = "id,en";
const MAX_FILENAME_TEMPLATE_CHARS = 200;
const MAX_RATE_LIMIT_CHARS = 24;
const MAX_PROXY_URL_CHARS = 512;
const ALLOWED_PROXY_SCHEMES = new Set([
  "http",
  "https",
  "socks4",
  "socks5",
  "socks5h",
]);
const BROWSER_PREVIEW_DIR = "~/Downloads/Simpan";
const BROWSER_PREVIEW_CONFIG_PATH = "~/.config/simpan/settings.json (Preview)";
const PREVIEW_STORAGE_KEY = "simpan-preview-settings-v1";

const DEFAULT_APP_SETTINGS: AppSettings = {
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
};

const RATE_LIMIT_CHIPS: ReadonlyArray<{
  label: string;
  value: string | null;
}> = [
  { label: "Tanpa Batas", value: null },
  { label: "500K", value: "500K" },
  { label: "1M", value: "1M" },
  { label: "2M", value: "2M" },
  { label: "5M", value: "5M" },
  { label: "10M", value: "10M" },
];

interface QualityPresetChoice {
  preset: DownloadQualityPreset;
  key: DownloadQualityPreset["type"];
  label: string;
  caption: string;
  isAudio?: boolean;
}

const QUALITY_PRESET_CHOICES: readonly QualityPresetChoice[] = [
  {
    preset: { type: "best" },
    key: "best",
    label: "Terbaik",
    caption: "Resolusi tertinggi otomatis",
  },
  {
    preset: { type: "p1080" },
    key: "p1080",
    label: "1080p Full HD",
    caption: "Tajam & kompatibel luas",
  },
  {
    preset: { type: "p720" },
    key: "p720",
    label: "720p HD",
    caption: "Seimbang & hemat ruang",
  },
  {
    preset: { type: "p480" },
    key: "p480",
    label: "480p SD",
    caption: "Ringan untuk koneksi lambat",
  },
  {
    preset: { type: "audio_mp3" },
    key: "audio_mp3",
    label: "Audio MP3",
    caption: "Ekstrak suara via FFmpeg",
    isAudio: true,
  },
  {
    preset: { type: "audio_m4a" },
    key: "audio_m4a",
    label: "Audio M4A",
    caption: "Audio AAC efisien",
    isAudio: true,
  },
] as const;

const AUDIO_QUALITY_CHOICES: ReadonlyArray<{
  value: AudioQuality;
  label: string;
  caption: string;
}> = [
  { value: "best", label: "Terbaik (VBR 0)", caption: "Kualitas tertinggi" },
  { value: "kbps320", label: "320 kbps", caption: "Studio / jernih" },
  { value: "kbps192", label: "192 kbps", caption: "Seimbang" },
  { value: "kbps128", label: "128 kbps", caption: "Ukuran ringkas" },
];

const SUBTITLE_MODE_CHOICES: ReadonlyArray<{
  value: SubtitleDownloadMode;
  label: string;
  caption: string;
}> = [
  { value: "none", label: "Tanpa Subtitle", caption: "Hanya media utama" },
  { value: "srt_file", label: "File .SRT", caption: "Simpan terpisah" },
  { value: "embed", label: "Embed Video", caption: "Tanam ke dalam video" },
];

const FILENAME_TEMPLATE_CHIPS: ReadonlyArray<{
  label: string;
  template: string;
}> = [
  { label: "Judul + ID (Default)", template: "%(title).120B [%(id)s].%(ext)s" },
  { label: "Kreator - Judul", template: "%(uploader)s - %(title).100B.%(ext)s" },
  {
    label: "Tanggal - Judul",
    template: "%(upload_date)s - %(title).100B.%(ext)s",
  },
  { label: "Judul Saja", template: "%(title).120B.%(ext)s" },
];

const SUBTITLE_LANG_CHIPS = ["id,en", "id", "en", "id,en,ms"] as const;

const THEME_PREFERENCE_CHOICES: ReadonlyArray<{
  value: "dark" | "light" | null;
  key: "system" | "dark" | "light";
  label: string;
  caption: string;
}> = [
  { value: null, key: "system", label: "Ikuti Sistem", caption: "Otomatis OS" },
  { value: "dark", key: "dark", label: "Gelap", caption: "Nyaman malam hari" },
  {
    value: "light",
    key: "light",
    label: "Terang",
    caption: "Kontras siang hari",
  },
];

const CONCURRENCY_MARKS = [1, 2, 3, 4, 5, 6] as const;

/**
 * Navigasi keyboard standar WAI-ARIA untuk `role="radiogroup"` (panah Kiri/Kanan/Atas/Bawah,
 * Home, End) sekaligus memindahkan fokus keyboard ke opsi radio terpilih.
 */
function handleRadioGroupKeyDown<T>(
  event: ReactKeyboardEvent<HTMLButtonElement>,
  items: readonly T[],
  currentIndex: number,
  onSelect: (item: T) => void,
): void {
  if (items.length === 0) return;

  let nextIndex: number | null = null;
  switch (event.key) {
    case "ArrowRight":
    case "ArrowDown":
      nextIndex = (currentIndex + 1) % items.length;
      break;
    case "ArrowLeft":
    case "ArrowUp":
      nextIndex = (currentIndex - 1 + items.length) % items.length;
      break;
    case "Home":
      nextIndex = 0;
      break;
    case "End":
      nextIndex = items.length - 1;
      break;
    default:
      return;
  }

  event.preventDefault();
  onSelect(items[nextIndex]);

  const group = event.currentTarget.closest('[role="radiogroup"]');
  const radios = group?.querySelectorAll<HTMLButtonElement>('[role="radio"]');
  radios?.[nextIndex]?.focus();
}

function describeConcurrency(value: number): string {
  if (value <= 1) {
    return "1 unduhan sekaligus — paling hemat bandwidth & CPU.";
  }
  if (value <= 3) {
    return `${value} unduhan paralel — seimbang untuk pemakaian harian (rekomendasi: 2).`;
  }
  return `${value} unduhan paralel — cepat untuk koneksi internet berkecepatan tinggi.`;
}

function validateFilenameTemplateClient(raw: string): string | null {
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

function validateSubtitleLangClient(raw: string): string | null {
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

function normalizeRateLimitClient(raw: string | null): string | null {
  const trimmed = raw?.trim() ?? "";
  if (!trimmed) return null;
  const match = trimmed.match(/^(\d+(?:\.\d+)?)([bkmgBKMG])?$/);
  if (!match) return trimmed;
  return `${match[1]}${match[2] ? match[2].toUpperCase() : ""}`;
}

function validateRateLimitClient(raw: string | null): string | null {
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
  if (/[\s\u0000-\u001F\u007F]/.test(trimmed) || !/^[\x20-\x7E]+$/.test(trimmed)) {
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

function normalizeProxyUrlClient(raw: string | null): string | null {
  const trimmed = raw?.trim() ?? "";
  if (!trimmed) return null;
  const match = trimmed.match(/^([a-zA-Z][a-zA-Z0-9+.-]*):\/\/(.*)$/);
  if (!match) return trimmed;
  return `${match[1].toLowerCase()}://${match[2]}`;
}

function validateProxyUrlClient(raw: string | null): string | null {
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

function areSettingsEqual(a: AppSettings, b: AppSettings): boolean {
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

function loadPreviewSettings(): AppSettings {
  if (typeof window === "undefined") {
    return DEFAULT_APP_SETTINGS;
  }
  try {
    const raw = window.localStorage.getItem(PREVIEW_STORAGE_KEY);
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

function savePreviewSettings(settings: AppSettings): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(PREVIEW_STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Abaikan jika penyimpanan browser terbatas.
  }
}

export function SettingsView({
  activeTheme,
  onApplyThemePreference,
  onSettingsChanged,
  externalClipboardWatcherEnabled,
}: SettingsViewProps) {
  const isDesktopRuntime = isTauriRuntime();
  const { pushToast } = useToast();

  const filenameInputId = useId();
  const filenameErrorId = useId();
  const concurrencySliderId = useId();
  const subtitleLangInputId = useId();
  const subtitleLangErrorId = useId();
  const rateLimitInputId = useId();
  const rateLimitErrorId = useId();
  const proxyUrlInputId = useId();
  const proxyUrlErrorId = useId();

  const [savedSettings, setSavedSettings] =
    useState<AppSettings>(DEFAULT_APP_SETTINGS);
  const [draft, setDraft] = useState<AppSettings>(DEFAULT_APP_SETTINGS);
  const [osDefaultDir, setOsDefaultDir] = useState<string>(
    isDesktopRuntime ? "" : BROWSER_PREVIEW_DIR,
  );
  const [configPath, setConfigPath] = useState<string>(
    isDesktopRuntime ? "" : BROWSER_PREVIEW_CONFIG_PATH,
  );

  const [isLoading, setIsLoading] = useState<boolean>(true);
  const [isSaving, setIsSaving] = useState<boolean>(false);
  const [isResetting, setIsResetting] = useState<boolean>(false);
  const [confirmResetOpen, setConfirmResetOpen] = useState<boolean>(false);
  const [isPickingDir, setIsPickingDir] = useState<boolean>(false);
  const [dirError, setDirError] = useState<string | null>(null);
  const [bannerError, setBannerError] = useState<string | null>(null);
  const [lastSavedLabel, setLastSavedLabel] = useState<string | null>(null);
  const [ytDlpStatus, setYtDlpStatus] = useState<YtDlpUpdateStatus | null>(
    () =>
      isDesktopRuntime
        ? null
        : {
            installed: true,
            currentVersion: "2026.07.01",
            binaryPath: "~/.local/bin/yt-dlp (Preview)",
            freshness: "outdated",
            ageDays: 176,
            isOutdated: true,
            needsAttention: true,
            installMethod: "standalone",
            canSelfUpdate: true,
            recommendedCommand: "yt-dlp -U",
            summaryMessage:
              "Simulasi pratinjau: yt-dlp v2026.07.01 berusia ~176 hari. Jalankan pembaruan agar dukungan 7 platform tetap lancar.",
            platformOs: "linux",
          },
  );
  const [isCheckingYtDlp, setIsCheckingYtDlp] = useState<boolean>(false);
  const [isUpdatingYtDlp, setIsUpdatingYtDlp] = useState<boolean>(false);
  const [ytDlpActionResult, setYtDlpActionResult] =
    useState<YtDlpUpdateActionResult | null>(null);

  const refreshYtDlpStatus = useCallback(async () => {
    if (!isDesktopRuntime) return;
    setIsCheckingYtDlp(true);
    try {
      const status = await checkYtDlpUpdateStatus();
      setYtDlpStatus(status);
    } catch {
      // Abaikan bila backend belum tersedia.
    } finally {
      setIsCheckingYtDlp(false);
    }
  }, [isDesktopRuntime]);

  useEffect(() => {
    void refreshYtDlpStatus();
  }, [refreshYtDlpStatus]);

  const handleRunSettingsYtDlpUpdate = useCallback(async () => {
    if (isUpdatingYtDlp) return;

    if (!isDesktopRuntime) {
      setIsUpdatingYtDlp(true);
      window.setTimeout(() => {
        const simulated: YtDlpUpdateActionResult = {
          ok: true,
          outcome: "updated",
          previousVersion: ytDlpStatus?.currentVersion ?? "2026.07.01",
          newVersion: "2026.12.24",
          recommendedCommand: "yt-dlp -U",
          message:
            "Simulasi Preview Browser: yt-dlp berhasil diperbarui ke v2026.12.24.",
          rawOutput: null,
        };
        setYtDlpActionResult(simulated);
        setYtDlpStatus((prev) =>
          prev
            ? {
                ...prev,
                currentVersion: "2026.12.24",
                freshness: "current",
                ageDays: 0,
                isOutdated: false,
                needsAttention: false,
                summaryMessage:
                  "Simulasi pratinjau: yt-dlp v2026.12.24 tergolong baru (~0 hari) dan siap digunakan.",
              }
            : prev,
        );
        setIsUpdatingYtDlp(false);
        pushToast({
          tone: "success",
          title: "Pembaruan yt-dlp (Preview)",
          message: simulated.message,
          durationMs: 3800,
        });
      }, 400);
      return;
    }

    setIsUpdatingYtDlp(true);
    setYtDlpActionResult(null);
    try {
      const result = await runYtDlpUpdate();
      setYtDlpActionResult(result);
      if (result.ok) {
        pushToast({
          tone: "success",
          title:
            result.outcome === "updated"
              ? "yt-dlp Berhasil Diperbarui"
              : "yt-dlp Sudah Terbaru",
          message: result.message,
          durationMs: 4400,
        });
        await refreshYtDlpStatus();
      } else {
        pushToast({
          tone: result.outcome === "managed_externally" ? "warning" : "error",
          title:
            result.outcome === "managed_externally"
              ? "Perbarui via Package Manager"
              : "Pembaruan yt-dlp Gagal",
          message: result.message,
          durationMs: 6000,
        });
      }
    } catch (err) {
      const message =
        err instanceof Error
          ? err.message
          : "Gagal menjalankan pembaruan yt-dlp.";
      pushToast({
        tone: "error",
        title: "Pembaruan yt-dlp Gagal",
        message,
      });
    } finally {
      setIsUpdatingYtDlp(false);
    }
  }, [
    isDesktopRuntime,
    isUpdatingYtDlp,
    pushToast,
    refreshYtDlpStatus,
    ytDlpStatus?.currentVersion,
  ]);

  const handleCopyYtDlpCommand = useCallback(async () => {
    const command = ytDlpStatus?.recommendedCommand;
    if (!command) return;
    try {
      await navigator.clipboard.writeText(command);
      pushToast({
        tone: "info",
        title: "Perintah Pembaruan Disalin",
        message: command,
        durationMs: 2800,
      });
    } catch {
      pushToast({
        tone: "warning",
        title: "Clipboard Tidak Tersedia",
        message: `Salin perintah secara manual: ${command}`,
        durationMs: 3200,
      });
    }
  }, [pushToast, ytDlpStatus?.recommendedCommand]);

  const loadSettings = useCallback(async () => {
    setIsLoading(true);
    setBannerError(null);

    if (!isDesktopRuntime) {
      const preview = loadPreviewSettings();
      setSavedSettings(preview);
      setDraft(preview);
      setOsDefaultDir(BROWSER_PREVIEW_DIR);
      setConfigPath(BROWSER_PREVIEW_CONFIG_PATH);
      onSettingsChanged?.(preview);
      setIsLoading(false);
      return;
    }

    try {
      const [settingsResp, fallbackDir] = await Promise.all([
        getAppSettings(),
        getDefaultDownloadDir().catch(() => ""),
      ]);

      setSavedSettings(settingsResp.settings);
      setDraft(settingsResp.settings);
      setConfigPath(settingsResp.configPath);
      if (fallbackDir) {
        setOsDefaultDir(fallbackDir);
      }
      onSettingsChanged?.(settingsResp.settings);

      if (!settingsResp.ok && settingsResp.errorMessage) {
        setBannerError(settingsResp.errorMessage);
      }
    } catch (err) {
      setBannerError(
        err instanceof Error
          ? err.message
          : "Gagal memuat konfigurasi lokal dari backend Rust.",
      );
    } finally {
      setIsLoading(false);
    }
  }, [isDesktopRuntime, onSettingsChanged]);

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  // Sinkronkan toggle clipboard jika pengguna mengubahnya lewat tombol cepat di header.
  useEffect(() => {
    if (typeof externalClipboardWatcherEnabled !== "boolean" || isLoading) {
      return;
    }
    setSavedSettings((prev) =>
      prev.clipboardWatcherEnabled === externalClipboardWatcherEnabled
        ? prev
        : { ...prev, clipboardWatcherEnabled: externalClipboardWatcherEnabled },
    );
    setDraft((prev) =>
      prev.clipboardWatcherEnabled === externalClipboardWatcherEnabled
        ? prev
        : { ...prev, clipboardWatcherEnabled: externalClipboardWatcherEnabled },
    );
  }, [externalClipboardWatcherEnabled, isLoading]);

  const filenameError = useMemo(
    () => validateFilenameTemplateClient(draft.filenameTemplate),
    [draft.filenameTemplate],
  );
  const subtitleLangError = useMemo(
    () => validateSubtitleLangClient(draft.defaultSubtitleLang),
    [draft.defaultSubtitleLang],
  );
  const rateLimitError = useMemo(
    () => validateRateLimitClient(draft.downloadRateLimit),
    [draft.downloadRateLimit],
  );
  const proxyUrlError = useMemo(
    () => validateProxyUrlClient(draft.proxyUrl),
    [draft.proxyUrl],
  );

  const hasValidationError = Boolean(
    filenameError || subtitleLangError || rateLimitError || proxyUrlError,
  );
  const isDirty = useMemo(
    () => !areSettingsEqual(draft, savedSettings),
    [draft, savedSettings],
  );

  const activeFolderPath =
    draft.defaultDownloadDir?.trim() || osDefaultDir || "Folder Downloads OS";

  const handlePickDefaultFolder = useCallback(async () => {
    setDirError(null);

    if (!isDesktopRuntime) {
      const demoPath =
        draft.defaultDownloadDir === "~/Videos/Simpan"
          ? "~/Downloads/Simpan/Koleksi"
          : "~/Videos/Simpan";
      setDraft((prev) => ({ ...prev, defaultDownloadDir: demoPath }));
      pushToast({
        tone: "info",
        title: "Simulasi Pilih Folder",
        message: `Folder pratinjau diatur ke ${demoPath}. Klik Simpan Pengaturan untuk menerapkan.`,
        durationMs: 3600,
      });
      return;
    }

    setIsPickingDir(true);
    try {
      const selected = await pickDownloadDirectory(
        draft.defaultDownloadDir || osDefaultDir || undefined,
      );
      if (!selected) {
        return;
      }

      const validation = await validateDownloadDir(selected);
      if (validation.valid && validation.writable) {
        const normalized = validation.normalizedPath ?? selected;
        setDraft((prev) => ({ ...prev, defaultDownloadDir: normalized }));
        setDirError(null);
      } else {
        setDirError(
          validation.message ??
            "Folder yang dipilih tidak valid atau tidak memiliki izin tulis.",
        );
      }
    } catch (err) {
      setDirError(
        err instanceof Error
          ? err.message
          : "Gagal membuka dialog pemilih folder sistem.",
      );
    } finally {
      setIsPickingDir(false);
    }
  }, [draft.defaultDownloadDir, isDesktopRuntime, osDefaultDir, pushToast]);

  const handleResetFolderToOsDefault = useCallback(() => {
    setDirError(null);
    setDraft((prev) => ({ ...prev, defaultDownloadDir: null }));
  }, []);

  const handleOpenFolderInExplorer = useCallback(async () => {
    if (!isDesktopRuntime) {
      pushToast({
        tone: "info",
        title: "Preview Browser",
        message:
          "Aksi membuka folder di file manager OS tersedia saat dijalankan di aplikasi desktop Tauri.",
        durationMs: 3400,
      });
      return;
    }

    const targetDir = draft.defaultDownloadDir || osDefaultDir;
    if (!targetDir) return;

    try {
      const resp = await revealInFolder(null, targetDir);
      if (!resp.ok) {
        pushToast({
          tone: "error",
          title: "Gagal Membuka Folder",
          message: resp.message ?? "Folder tujuan tidak dapat dibuka.",
        });
      }
    } catch (err) {
      pushToast({
        tone: "error",
        title: "Gagal Membuka Folder",
        message:
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat membuka folder.",
      });
    }
  }, [draft.defaultDownloadDir, isDesktopRuntime, osDefaultDir, pushToast]);

  const handleSelectThemePreference = useCallback(
    (nextTheme: "dark" | "light" | null) => {
      setDraft((prev) => ({ ...prev, theme: nextTheme }));
      onApplyThemePreference?.(nextTheme);
    },
    [onApplyThemePreference],
  );

  const handleDiscardChanges = useCallback(() => {
    setDraft(savedSettings);
    setDirError(null);
    setBannerError(null);
    setConfirmResetOpen(false);
    onApplyThemePreference?.(savedSettings.theme);
  }, [onApplyThemePreference, savedSettings]);

  const handleSaveSettings = useCallback(
    async (event?: FormEvent<HTMLFormElement>) => {
      event?.preventDefault();
      if (hasValidationError || isSaving || isResetting) {
        return;
      }

      setIsSaving(true);
      setBannerError(null);
      setConfirmResetOpen(false);

      const normalizedPayload: AppSettings = {
        ...draft,
        defaultDownloadDir: draft.defaultDownloadDir?.trim() || null,
        filenameTemplate: draft.filenameTemplate.trim(),
        defaultSubtitleLang:
          draft.defaultSubtitleLang.trim() || DEFAULT_SUBTITLE_LANG,
        maxConcurrentDownloads: Math.min(
          6,
          Math.max(1, Math.round(draft.maxConcurrentDownloads)),
        ),
        downloadRateLimit: normalizeRateLimitClient(draft.downloadRateLimit),
        proxyUrl: normalizeProxyUrlClient(draft.proxyUrl),
      };

      if (!isDesktopRuntime) {
        savePreviewSettings(normalizedPayload);
        setSavedSettings(normalizedPayload);
        setDraft(normalizedPayload);
        onApplyThemePreference?.(normalizedPayload.theme);
        onSettingsChanged?.(normalizedPayload);
        setLastSavedLabel(
          new Date().toLocaleTimeString("id-ID", {
            hour: "2-digit",
            minute: "2-digit",
          }),
        );
        pushToast({
          tone: "success",
          title: "Pengaturan Disimpan (Preview)",
          message:
            "Perubahan disimpan ke penyimpanan browser lokal. Di aplikasi desktop, pengaturan tersimpan di settings.json.",
          durationMs: 3600,
        });
        setIsSaving(false);
        return;
      }

      try {
        const resp = await updateAppSettings(normalizedPayload);
        setConfigPath(resp.configPath);
        if (!resp.ok) {
          const message =
            resp.errorMessage ?? "Pengaturan gagal divalidasi oleh backend.";
          setBannerError(message);
          pushToast({
            tone: "error",
            title: "Gagal Menyimpan Pengaturan",
            message,
            durationMs: 5200,
          });
          return;
        }

        setSavedSettings(resp.settings);
        setDraft(resp.settings);
        onApplyThemePreference?.(resp.settings.theme);
        onSettingsChanged?.(resp.settings);
        setLastSavedLabel(
          new Date().toLocaleTimeString("id-ID", {
            hour: "2-digit",
            minute: "2-digit",
          }),
        );
        pushToast({
          tone: "success",
          title: "Pengaturan Tersimpan",
          message: `Konfigurasi lokal diperbarui (batas paralel: ${resp.settings.maxConcurrentDownloads} unduhan).`,
          durationMs: 3800,
        });
      } catch (err) {
        const message =
          err instanceof Error
            ? err.message
            : "Terjadi kesalahan saat menulis settings.json.";
        setBannerError(message);
        pushToast({
          tone: "error",
          title: "Gagal Menyimpan Pengaturan",
          message,
          durationMs: 5200,
        });
      } finally {
        setIsSaving(false);
      }
    },
    [
      draft,
      hasValidationError,
      isDesktopRuntime,
      isResetting,
      isSaving,
      onApplyThemePreference,
      onSettingsChanged,
      pushToast,
    ],
  );

  const handleConfirmReset = useCallback(async () => {
    setIsResetting(true);
    setBannerError(null);
    setDirError(null);

    if (!isDesktopRuntime) {
      savePreviewSettings(DEFAULT_APP_SETTINGS);
      setSavedSettings(DEFAULT_APP_SETTINGS);
      setDraft(DEFAULT_APP_SETTINGS);
      setConfirmResetOpen(false);
      onApplyThemePreference?.(DEFAULT_APP_SETTINGS.theme);
      onSettingsChanged?.(DEFAULT_APP_SETTINGS);
      pushToast({
        tone: "info",
        title: "Pengaturan Direset",
        message: "Seluruh preferensi pratinjau dikembalikan ke nilai bawaan.",
        durationMs: 3600,
      });
      setIsResetting(false);
      return;
    }

    try {
      const resp = await resetAppSettings();
      setConfigPath(resp.configPath);
      if (!resp.ok) {
        const message =
          resp.errorMessage ?? "Gagal mereset pengaturan ke nilai default.";
        setBannerError(message);
        pushToast({
          tone: "error",
          title: "Gagal Reset Pengaturan",
          message,
        });
        return;
      }

      setSavedSettings(resp.settings);
      setDraft(resp.settings);
      setConfirmResetOpen(false);
      onApplyThemePreference?.(resp.settings.theme);
      onSettingsChanged?.(resp.settings);
      pushToast({
        tone: "success",
        title: "Pengaturan Dikembalikan ke Default",
        message: "Seluruh preferensi lokal telah direset dengan aman.",
        durationMs: 3800,
      });
    } catch (err) {
      const message =
        err instanceof Error
          ? err.message
          : "Gagal menghubungi backend untuk mereset pengaturan.";
      setBannerError(message);
      pushToast({
        tone: "error",
        title: "Gagal Reset Pengaturan",
        message,
      });
    } finally {
      setIsResetting(false);
    }
  }, [
    isDesktopRuntime,
    onApplyThemePreference,
    onSettingsChanged,
    pushToast,
  ]);

  const handleCopyConfigPath = useCallback(async () => {
    if (!configPath) return;
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(configPath);
        pushToast({
          tone: "info",
          title: "Path Konfigurasi Disalin",
          message: configPath,
          durationMs: 2800,
        });
      }
    } catch {
      pushToast({
        tone: "warning",
        title: "Clipboard Tidak Tersedia",
        message: "Salin path berkas konfigurasi secara manual.",
        durationMs: 3000,
      });
    }
  }, [configPath, pushToast]);

  const handleCopyDiagnostics = useCallback(async () => {
    try {
      const deps = isDesktopRuntime
        ? await checkDependencies().catch(() => null)
        : null;
      const report = buildDiagnosticsReport({
        isDesktopRuntime,
        settings: savedSettings,
        dependencies: deps,
        ytDlpStatus,
        activeTheme,
      });

      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(report);
        pushToast({
          tone: "success",
          title: "Info Diagnostik Disalin",
          message:
            "Ringkasan versi, engine, dan pengaturan (tanpa path pribadi/kredensial proxy) siap ditempel untuk laporan masalah.",
          durationMs: 4200,
        });
        return;
      }
    } catch {
      // Fallback di bawah bila clipboard tidak tersedia.
    }
    pushToast({
      tone: "warning",
      title: "Clipboard Tidak Tersedia",
      message: "Izin clipboard ditolak sehingga ringkasan diagnostik gagal disalin.",
      durationMs: 3600,
    });
  }, [activeTheme, isDesktopRuntime, pushToast, savedSettings, ytDlpStatus]);

  // Shortcut Ctrl/Cmd+S untuk menyimpan perubahan pengaturan dengan cepat.
  useEffect(() => {
    function handleWindowKeyDown(event: KeyboardEvent) {
      if (
        (event.ctrlKey || event.metaKey) &&
        !event.altKey &&
        event.key.toLowerCase() === "s"
      ) {
        event.preventDefault();
        if (
          isDirty &&
          !hasValidationError &&
          !isLoading &&
          !isSaving &&
          !isResetting
        ) {
          void handleSaveSettings();
        }
      }
    }

    window.addEventListener("keydown", handleWindowKeyDown);
    return () => window.removeEventListener("keydown", handleWindowKeyDown);
  }, [
    handleSaveSettings,
    hasValidationError,
    isDirty,
    isLoading,
    isResetting,
    isSaving,
  ]);

  const selectedQualityIndex = QUALITY_PRESET_CHOICES.findIndex(
    (item) => draft.defaultQualityPreset.type === item.key,
  );
  const selectedAudioIndex = AUDIO_QUALITY_CHOICES.findIndex(
    (choice) => draft.defaultAudioQuality === choice.value,
  );
  const selectedSubtitleIndex = SUBTITLE_MODE_CHOICES.findIndex(
    (choice) => draft.defaultSubtitleMode === choice.value,
  );
  const selectedThemeIndex = THEME_PREFERENCE_CHOICES.findIndex(
    (choice) => draft.theme === choice.value,
  );

  return (
    <form
      className="settings-view"
      onSubmit={(event) => {
        void handleSaveSettings(event);
      }}
      noValidate
    >
      {/* Header & sticky-friendly save bar */}
      <section className="card settings-hero-card">
        <div className="settings-hero-top">
          <div className="settings-hero-copy">
            <div className="settings-hero-title-row">
              <span className="settings-section-icon" aria-hidden="true">
                <SettingsIcon />
              </span>
              <h3>Preferensi Lokal Simpan</h3>
              {!isDesktopRuntime && (
                <span className="preview-mode-badge">Preview Browser</span>
              )}
              {isDirty ? (
                <span className="settings-dirty-pill" role="status">
                  Perubahan belum disimpan
                </span>
              ) : lastSavedLabel ? (
                <span className="settings-saved-pill" role="status">
                  <CheckCircleIcon className="settings-inline-icon" />
                  Tersimpan {lastSavedLabel}
                </span>
              ) : null}
            </div>
            <p className="card-desc">
              Semua pengaturan disimpan secara lokal di perangkat Anda (
              <code>settings.json</code>) tanpa akun atau cloud. Perubahan batas
              paralel langsung disinkronkan dengan antrean unduhan.
            </p>
          </div>

          <div className="settings-hero-actions">
            {isDirty && (
              <button
                type="button"
                className="btn-secondary"
                onClick={handleDiscardChanges}
                disabled={isSaving || isResetting}
              >
                Batalkan
              </button>
            )}
            <button
              type="submit"
              className="btn-primary settings-save-btn"
              title="Simpan Pengaturan (Ctrl+S)"
              disabled={isLoading || isSaving || isResetting || !isDirty || hasValidationError}
            >
              <SaveIcon className="settings-btn-icon" />
              <span>{isSaving ? "Menyimpan..." : "Simpan Pengaturan"}</span>
            </button>
          </div>
        </div>

        {bannerError && (
          <div className="settings-alert is-error" role="alert">
            <AlertTriangleIcon className="settings-alert-icon" />
            <span>{bannerError}</span>
          </div>
        )}
      </section>

      {isLoading ? (
        <section className="card settings-loading-card" aria-busy="true">
          <RefreshIcon className="settings-loading-spinner" />
          <span>Memuat pengaturan lokal Simpan...</span>
        </section>
      ) : (
        <div className="settings-sections-grid">
          {/* 1. Folder Unduhan & Template Nama File */}
          <section className="card settings-section-card">
            <header className="settings-card-header">
              <span className="settings-section-icon" aria-hidden="true">
                <FolderIcon />
              </span>
              <div>
                <h4>Folder Simpan &amp; Penamaan File</h4>
                <p>
                  Tentukan direktori tujuan bawaan dan format nama berkas hasil
                  unduhan <code>yt-dlp</code>.
                </p>
              </div>
            </header>

            <div className="settings-field-group">
              <div className="settings-field-label-row">
                <span className="settings-field-label">
                  Folder Unduhan Default
                </span>
                <span
                  className={
                    draft.defaultDownloadDir
                      ? "settings-origin-tag is-custom"
                      : "settings-origin-tag"
                  }
                >
                  {draft.defaultDownloadDir
                    ? "Folder Kustom"
                    : "Default Sistem OS"}
                </span>
              </div>

              <div className="settings-folder-box">
                <code
                  className="settings-folder-path"
                  title={activeFolderPath}
                >
                  {activeFolderPath}
                </code>
                <div className="settings-folder-actions">
                  <button
                    type="button"
                    className="btn-secondary settings-compact-btn"
                    onClick={() => {
                      void handlePickDefaultFolder();
                    }}
                    disabled={isPickingDir || isSaving}
                  >
                    <FolderIcon className="settings-btn-icon" />
                    <span>
                      {isPickingDir ? "Memilih..." : "Pilih Folder"}
                    </span>
                  </button>
                  {draft.defaultDownloadDir && (
                    <button
                      type="button"
                      className="btn-secondary settings-compact-btn"
                      onClick={handleResetFolderToOsDefault}
                      disabled={isSaving}
                    >
                      Gunakan Default OS
                    </button>
                  )}
                  <button
                    type="button"
                    className="btn-secondary settings-compact-btn"
                    onClick={() => {
                      void handleOpenFolderInExplorer();
                    }}
                    title="Buka folder tujuan di file manager sistem"
                    aria-label="Buka folder unduhan default di file manager"
                  >
                    <ExternalLinkIcon className="settings-btn-icon" />
                    <span>Buka</span>
                  </button>
                </div>
              </div>

              {dirError && (
                <p className="settings-field-error" role="alert">
                  {dirError}
                </p>
              )}
            </div>

            <div className="settings-divider" />

            <div className="settings-field-group">
              <div className="settings-field-label-row">
                <label
                  htmlFor={filenameInputId}
                  className="settings-field-label"
                >
                  Template Nama File (<code>yt-dlp -o</code>)
                </label>
                <span className="settings-char-counter">
                  {Array.from(draft.filenameTemplate.trim()).length}/
                  {MAX_FILENAME_TEMPLATE_CHARS}
                </span>
              </div>

              <input
                id={filenameInputId}
                type="text"
                className={
                  filenameError
                    ? "settings-text-input is-mono is-invalid"
                    : "settings-text-input is-mono"
                }
                value={draft.filenameTemplate}
                onChange={(event) =>
                  setDraft((prev) => ({
                    ...prev,
                    filenameTemplate: event.target.value,
                  }))
                }
                placeholder={DEFAULT_OUTPUT_TEMPLATE}
                aria-invalid={Boolean(filenameError)}
                aria-describedby={filenameError ? filenameErrorId : undefined}
                spellCheck={false}
              />

              <div className="settings-chip-row" aria-label="Preset template nama file">
                {FILENAME_TEMPLATE_CHIPS.map((chip) => {
                  const active =
                    draft.filenameTemplate.trim() === chip.template;
                  return (
                    <button
                      key={chip.template}
                      type="button"
                      className={
                        active ? "settings-chip is-active" : "settings-chip"
                      }
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          filenameTemplate: chip.template,
                        }))
                      }
                    >
                      {chip.label}
                    </button>
                  );
                })}
              </div>

              {filenameError ? (
                <p
                  id={filenameErrorId}
                  className="settings-field-error"
                  role="alert"
                >
                  {filenameError}
                </p>
              ) : (
                <p className="settings-field-hint">
                  Mendukung token seperti <code>%(title)s</code>,{" "}
                  <code>%(uploader)s</code>, <code>%(id)s</code>,{" "}
                  <code>%(upload_date)s</code>, dan wajib diakhiri{" "}
                  <code>.%(ext)s</code>. Karakter <code>/</code>,{" "}
                  <code>\</code>, dan <code>..</code> ditolak demi keamanan.
                </p>
              )}
            </div>
          </section>

          {/* 2. Preset Kualitas & Audio Default */}
          <section className="card settings-section-card">
            <header className="settings-card-header">
              <span className="settings-section-icon" aria-hidden="true">
                <SlidersIcon />
              </span>
              <div>
                <h4>Kualitas Video &amp; Audio Default</h4>
                <p>
                  Preset awal yang dipilih saat memulai unduhan tunggal, batch,
                  atau playlist.
                </p>
              </div>
            </header>

            <div className="settings-field-group">
              <span className="settings-field-label">
                Preset Kualitas Utama
              </span>
              <div
                className="settings-preset-grid"
                role="radiogroup"
                aria-label="Preset kualitas unduhan default"
              >
                {QUALITY_PRESET_CHOICES.map((item, idx) => {
                  const selected = draft.defaultQualityPreset.type === item.key;
                  const isTabStop =
                    selected || (selectedQualityIndex === -1 && idx === 0);
                  return (
                    <button
                      key={item.key}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      tabIndex={isTabStop ? 0 : -1}
                      className={
                        selected
                          ? "settings-radio-card is-selected"
                          : "settings-radio-card"
                      }
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          defaultQualityPreset: item.preset,
                        }))
                      }
                      onKeyDown={(event) =>
                        handleRadioGroupKeyDown(
                          event,
                          QUALITY_PRESET_CHOICES,
                          idx,
                          (choice) =>
                            setDraft((prev) => ({
                              ...prev,
                              defaultQualityPreset: choice.preset,
                            })),
                        )
                      }
                    >
                      <div className="settings-radio-card-head">
                        <strong>{item.label}</strong>
                        {item.isAudio && (
                          <MusicIcon className="settings-mini-icon" />
                        )}
                      </div>
                      <span>{item.caption}</span>
                    </button>
                  );
                })}
              </div>
              {draft.defaultQualityPreset.type === "custom" && (
                <p className="settings-field-hint">
                  Saat ini tersimpan format kustom{" "}
                  <code>#{draft.defaultQualityPreset.formatId}</code>. Pilih
                  salah satu preset standar di atas untuk menggantinya.
                </p>
              )}
            </div>

            <div className="settings-divider" />

            <div className="settings-field-group">
              <span className="settings-field-label">
                Bitrate Ekstraksi Audio (MP3 / M4A via FFmpeg)
              </span>
              <div
                className="settings-segmented-grid"
                role="radiogroup"
                aria-label="Bitrate default ekstraksi audio"
              >
                {AUDIO_QUALITY_CHOICES.map((choice, idx) => {
                  const selected = draft.defaultAudioQuality === choice.value;
                  const isTabStop =
                    selected || (selectedAudioIndex === -1 && idx === 0);
                  return (
                    <button
                      key={choice.value}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      tabIndex={isTabStop ? 0 : -1}
                      className={
                        selected
                          ? "settings-segment-btn is-selected"
                          : "settings-segment-btn"
                      }
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          defaultAudioQuality: choice.value,
                        }))
                      }
                      onKeyDown={(event) =>
                        handleRadioGroupKeyDown(
                          event,
                          AUDIO_QUALITY_CHOICES,
                          idx,
                          (nextChoice) =>
                            setDraft((prev) => ({
                              ...prev,
                              defaultAudioQuality: nextChoice.value,
                            })),
                        )
                      }
                    >
                      <strong>{choice.label}</strong>
                      <span>{choice.caption}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="settings-divider" />

            <div className="settings-toggle-stack">
              <div className="settings-toggle-row">
                <div className="settings-toggle-copy">
                  <strong>Sematkan Metadata Media</strong>
                  <p>
                    Menulis informasi judul, kreator, dan tanggal rilis ke file
                    video/audio hasil unduhan.
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={draft.embedMetadata}
                  aria-label="Sematkan Metadata Media"
                  className={
                    draft.embedMetadata
                      ? "settings-switch is-on"
                      : "settings-switch"
                  }
                  onClick={() =>
                    setDraft((prev) => ({
                      ...prev,
                      embedMetadata: !prev.embedMetadata,
                    }))
                  }
                >
                  <span className="settings-switch-thumb" />
                </button>
              </div>

              <div className="settings-toggle-row">
                <div className="settings-toggle-copy">
                  <strong>Sematkan Cover Thumbnail Audio</strong>
                  <p>
                    Menyematkan gambar sampul (dikonversi ke JPG) saat
                    mengekstrak audio MP3 atau M4A.
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={draft.embedThumbnail}
                  aria-label="Sematkan Cover Thumbnail Audio"
                  className={
                    draft.embedThumbnail
                      ? "settings-switch is-on"
                      : "settings-switch"
                  }
                  onClick={() =>
                    setDraft((prev) => ({
                      ...prev,
                      embedThumbnail: !prev.embedThumbnail,
                    }))
                  }
                >
                  <span className="settings-switch-thumb" />
                </button>
              </div>
            </div>
          </section>

          {/* 3. Antrean Paralel & Subtitle Default */}
          <section className="card settings-section-card">
            <header className="settings-card-header">
              <span className="settings-section-icon" aria-hidden="true">
                <GaugeIcon />
              </span>
              <div>
                <h4>Performa Antrean &amp; Subtitle</h4>
                <p>
                  Atur jumlah unduhan bersamaan dan preferensi teks terjemahan
                  (CC) bawaan.
                </p>
              </div>
            </header>

            <div className="settings-field-group">
              <div className="settings-field-label-row">
                <label
                  htmlFor={concurrencySliderId}
                  className="settings-field-label"
                >
                  Batas Unduhan Paralel
                </label>
                <span className="settings-concurrency-badge">
                  {draft.maxConcurrentDownloads} paralel
                </span>
              </div>

              <div className="settings-slider-wrap">
                <input
                  id={concurrencySliderId}
                  type="range"
                  min={1}
                  max={6}
                  step={1}
                  value={draft.maxConcurrentDownloads}
                  onChange={(event) =>
                    setDraft((prev) => ({
                      ...prev,
                      maxConcurrentDownloads: Number(event.target.value),
                    }))
                  }
                  className="settings-range-slider"
                  aria-valuemin={1}
                  aria-valuemax={6}
                  aria-valuenow={draft.maxConcurrentDownloads}
                  aria-valuetext={`${draft.maxConcurrentDownloads} unduhan paralel`}
                />
                <div className="settings-slider-ticks" aria-hidden="true">
                  {CONCURRENCY_MARKS.map((mark) => (
                    <button
                      key={mark}
                      type="button"
                      tabIndex={-1}
                      className={
                        draft.maxConcurrentDownloads === mark
                          ? "settings-slider-tick is-active"
                          : "settings-slider-tick"
                      }
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          maxConcurrentDownloads: mark,
                        }))
                      }
                    >
                      {mark}
                    </button>
                  ))}
                </div>
              </div>

              <p className="settings-field-hint">
                {describeConcurrency(draft.maxConcurrentDownloads)}
              </p>
            </div>

            <div className="settings-divider" />

            <div className="settings-field-group">
              <div className="settings-field-label-row">
                <span className="settings-field-label settings-label-with-icon">
                  <SubtitlesIcon className="settings-inline-icon" />
                  Mode Subtitle Default
                </span>
              </div>

              <div
                className="settings-segmented-grid is-three"
                role="radiogroup"
                aria-label="Mode subtitle default"
              >
                {SUBTITLE_MODE_CHOICES.map((choice, idx) => {
                  const selected = draft.defaultSubtitleMode === choice.value;
                  const isTabStop =
                    selected || (selectedSubtitleIndex === -1 && idx === 0);
                  return (
                    <button
                      key={choice.value}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      tabIndex={isTabStop ? 0 : -1}
                      className={
                        selected
                          ? "settings-segment-btn is-selected"
                          : "settings-segment-btn"
                      }
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          defaultSubtitleMode: choice.value,
                        }))
                      }
                      onKeyDown={(event) =>
                        handleRadioGroupKeyDown(
                          event,
                          SUBTITLE_MODE_CHOICES,
                          idx,
                          (nextChoice) =>
                            setDraft((prev) => ({
                              ...prev,
                              defaultSubtitleMode: nextChoice.value,
                            })),
                        )
                      }
                    >
                      <strong>{choice.label}</strong>
                      <span>{choice.caption}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="settings-field-group">
              <label
                htmlFor={subtitleLangInputId}
                className="settings-field-label"
              >
                Prioritas Bahasa Subtitle
              </label>
              <input
                id={subtitleLangInputId}
                type="text"
                className={
                  subtitleLangError
                    ? "settings-text-input is-mono is-invalid"
                    : "settings-text-input is-mono"
                }
                value={draft.defaultSubtitleLang}
                onChange={(event) =>
                  setDraft((prev) => ({
                    ...prev,
                    defaultSubtitleLang: event.target.value,
                  }))
                }
                placeholder="id,en"
                aria-invalid={Boolean(subtitleLangError)}
                aria-describedby={
                  subtitleLangError ? subtitleLangErrorId : undefined
                }
                spellCheck={false}
              />

              <div
                className="settings-chip-row"
                aria-label="Preset bahasa subtitle"
              >
                {SUBTITLE_LANG_CHIPS.map((langCode) => {
                  const active =
                    draft.defaultSubtitleLang.trim() === langCode;
                  return (
                    <button
                      key={langCode}
                      type="button"
                      className={
                        active ? "settings-chip is-active" : "settings-chip"
                      }
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          defaultSubtitleLang: langCode,
                        }))
                      }
                    >
                      {langCode}
                    </button>
                  );
                })}
              </div>

              {subtitleLangError ? (
                <p
                  id={subtitleLangErrorId}
                  className="settings-field-error"
                  role="alert"
                >
                  {subtitleLangError}
                </p>
              ) : (
                <p className="settings-field-hint">
                  Pisahkan kode bahasa ISO dengan koma (kosongkan untuk memakai
                  default <code>id,en</code>).
                </p>
              )}
            </div>
          </section>

          {/* 4. Tampilan, Produktivitas & Penyimpanan Lokal */}
          <section className="card settings-section-card">
            <header className="settings-card-header">
              <span className="settings-section-icon" aria-hidden="true">
                {activeTheme === "dark" ? <MoonIcon /> : <SunIcon />}
              </span>
              <div>
                <h4>Tampilan, Produktivitas &amp; Reset</h4>
                <p>
                  Sesuaikan tema antarmuka, deteksi clipboard opt-in, serta
                  kelola berkas konfigurasi lokal.
                </p>
              </div>
            </header>

            <div className="settings-field-group">
              <span className="settings-field-label">Preferensi Tema</span>
              <div
                className="settings-segmented-grid is-three"
                role="radiogroup"
                aria-label="Preferensi tema tampilan"
              >
                {THEME_PREFERENCE_CHOICES.map((choice, idx) => {
                  const selected = draft.theme === choice.value;
                  const isTabStop =
                    selected || (selectedThemeIndex === -1 && idx === 0);
                  return (
                    <button
                      key={choice.key}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      tabIndex={isTabStop ? 0 : -1}
                      className={
                        selected
                          ? "settings-segment-btn is-selected"
                          : "settings-segment-btn"
                      }
                      onClick={() => handleSelectThemePreference(choice.value)}
                      onKeyDown={(event) =>
                        handleRadioGroupKeyDown(
                          event,
                          THEME_PREFERENCE_CHOICES,
                          idx,
                          (nextChoice) =>
                            handleSelectThemePreference(nextChoice.value),
                        )
                      }
                    >
                      <strong className="settings-theme-choice-title">
                        {choice.key === "system" ? (
                          <MonitorIcon className="settings-mini-icon" />
                        ) : choice.key === "dark" ? (
                          <MoonIcon className="settings-mini-icon" />
                        ) : (
                          <SunIcon className="settings-mini-icon" />
                        )}
                        {choice.label}
                      </strong>
                      <span>{choice.caption}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="settings-divider" />

            <div className="settings-toggle-row">
              <div className="settings-toggle-copy">
                <div className="settings-toggle-title-row">
                  <ClipboardIcon className="settings-inline-icon" />
                  <strong>Detektor Tautan Clipboard (Opt-In)</strong>
                  <span className="settings-privacy-pill">Opsional</span>
                </div>
                <p>
                  Mati secara default demi privasi. Saat aktif dan jendela
                  fokus, Simpan menawarkan auto-fill ketika Anda menyalin tautan
                  publik dari 7 platform yang didukung (tersinkronisasi dengan
                  tombol <strong>Clipboard</strong> di header).
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draft.clipboardWatcherEnabled}
                aria-label="Aktifkan Detektor Tautan Clipboard"
                className={
                  draft.clipboardWatcherEnabled
                    ? "settings-switch is-on"
                    : "settings-switch"
                }
                onClick={() =>
                  setDraft((prev) => ({
                    ...prev,
                    clipboardWatcherEnabled: !prev.clipboardWatcherEnabled,
                  }))
                }
              >
                <span className="settings-switch-thumb" />
              </button>
            </div>

            <div className="settings-divider" />

            {ytDlpStatus ? (
              <div className="settings-ytdlp-box">
                <div className="settings-ytdlp-head">
                  <div className="settings-toggle-title-row">
                    <TerminalIcon className="settings-inline-icon" />
                    <strong>Pembaruan Engine yt-dlp</strong>
                    <span
                      className={`dep-pill ${
                        ytDlpStatus.freshness === "current"
                          ? "is-ready"
                          : ytDlpStatus.freshness === "aging"
                            ? "is-aging"
                            : ytDlpStatus.freshness === "unknown"
                              ? "is-neutral"
                              : "is-missing"
                      }`}
                    >
                      {ytDlpStatus.currentVersion
                        ? `v${ytDlpStatus.currentVersion}`
                        : "Belum terpasang"}
                      {ytDlpStatus.ageDays != null
                        ? ` • ~${ytDlpStatus.ageDays} hari`
                        : ""}
                    </span>
                  </div>
                  <div className="settings-ytdlp-actions">
                    {isDesktopRuntime ? (
                      <button
                        type="button"
                        className="btn-secondary settings-compact-btn"
                        onClick={() => void refreshYtDlpStatus()}
                        disabled={isCheckingYtDlp || isUpdatingYtDlp}
                      >
                        <RefreshIcon
                          className={`settings-btn-icon${isCheckingYtDlp ? " is-spinning" : ""}`}
                        />
                        <span>Cek Versi</span>
                      </button>
                    ) : null}
                    {ytDlpStatus.installed ? (
                      <button
                        type="button"
                        className="btn-secondary settings-compact-btn"
                        onClick={() => void handleRunSettingsYtDlpUpdate()}
                        disabled={isUpdatingYtDlp || isCheckingYtDlp}
                      >
                        <RefreshIcon
                          className={`settings-btn-icon${isUpdatingYtDlp ? " is-spinning" : ""}`}
                        />
                        <span>
                          {isUpdatingYtDlp
                            ? "Memperbarui..."
                            : "Perbarui yt-dlp"}
                        </span>
                      </button>
                    ) : null}
                  </div>
                </div>

                <p className="settings-field-hint">
                  {ytDlpStatus.summaryMessage}
                </p>

                <div className="settings-config-path-row">
                  <code title={ytDlpStatus.recommendedCommand}>
                    {ytDlpStatus.recommendedCommand}
                  </code>
                  <button
                    type="button"
                    className="btn-secondary settings-icon-only-btn"
                    onClick={() => void handleCopyYtDlpCommand()}
                    title="Salin perintah pembaruan yt-dlp"
                    aria-label="Salin perintah pembaruan yt-dlp"
                  >
                    <CopyIcon className="settings-btn-icon" />
                  </button>
                </div>

                {ytDlpActionResult ? (
                  <p
                    className={
                      ytDlpActionResult.ok
                        ? "settings-ytdlp-feedback is-ok"
                        : "settings-ytdlp-feedback is-warn"
                    }
                    role={ytDlpActionResult.ok ? "status" : "alert"}
                  >
                    {ytDlpActionResult.message}
                  </p>
                ) : null}
              </div>
            ) : null}

            <div className="settings-storage-footer">
              <div className="settings-config-path-box">
                <div className="settings-config-path-head">
                  <InfoCircleIcon className="settings-inline-icon" />
                  <span>Lokasi berkas konfigurasi lokal</span>
                </div>
                <div className="settings-config-path-row">
                  <code title={configPath}>{configPath || "settings.json"}</code>
                  <button
                    type="button"
                    className="btn-secondary settings-icon-only-btn"
                    onClick={() => {
                      void handleCopyConfigPath();
                    }}
                    title="Salin path settings.json"
                    aria-label="Salin path berkas konfigurasi settings.json"
                  >
                    <CopyIcon className="settings-btn-icon" />
                  </button>
                </div>
              </div>

              <div className="settings-reset-zone">
                {!confirmResetOpen ? (
                  <>
                    <button
                      type="button"
                      className="btn-secondary settings-compact-btn"
                      onClick={() => {
                        void handleCopyDiagnostics();
                      }}
                      disabled={isSaving || isResetting}
                      title="Salin ringkasan diagnostik sistem tanpa path pribadi atau password proxy"
                    >
                      <CopyIcon className="settings-btn-icon" />
                      <span>Salin Info Diagnostik</span>
                    </button>

                    <button
                      type="button"
                      className="btn-secondary settings-reset-trigger"
                      onClick={() => setConfirmResetOpen(true)}
                      disabled={isSaving || isResetting}
                    >
                      <RefreshIcon className="settings-btn-icon" />
                      <span>Reset ke Default</span>
                    </button>
                  </>
                ) : (
                  <div className="settings-reset-confirm" role="alert">
                    <span>Kembalikan semua pengaturan ke nilai bawaan?</span>
                    <div className="settings-reset-confirm-actions">
                      <button
                        type="button"
                        className="btn-secondary settings-compact-btn"
                        onClick={() => setConfirmResetOpen(false)}
                        disabled={isResetting}
                      >
                        Batal
                      </button>
                      <button
                        type="button"
                        className="settings-danger-btn settings-compact-btn"
                        onClick={() => {
                          void handleConfirmReset();
                        }}
                        disabled={isResetting}
                      >
                        {isResetting ? "Mereset..." : "Ya, Reset Default"}
                      </button>
                    </div>
                  </div>
                )}
              </div>
            </div>
          </section>

          {/* 5. Jaringan Lanjutan (Batas Kecepatan & Proxy) */}
          <section className="card settings-section-card is-full-width">
            <header className="settings-card-header">
              <span className="settings-section-icon" aria-hidden="true">
                <GlobeIcon />
              </span>
              <div>
                <h4>Jaringan Lanjutan (Batas Kecepatan &amp; Proxy)</h4>
                <p>
                  Batasi bandwidth unduhan agar koneksi tetap lega, atau rutekan
                  permintaan inspeksi &amp; unduhan publik melalui proxy lokal
                  Anda.
                </p>
              </div>
            </header>

            <div className="settings-network-grid">
              <div className="settings-field-group">
                <div className="settings-field-label-row">
                  <label
                    htmlFor={rateLimitInputId}
                    className="settings-field-label"
                  >
                    Batas Kecepatan Unduhan (<code>--limit-rate</code>)
                  </label>
                  <span
                    className={
                      draft.downloadRateLimit?.trim()
                        ? "settings-origin-tag is-custom"
                        : "settings-origin-tag"
                    }
                  >
                    {draft.downloadRateLimit?.trim()
                      ? `${normalizeRateLimitClient(draft.downloadRateLimit)}/s`
                      : "Tanpa Batas"}
                  </span>
                </div>

                <div className="settings-input-with-clear">
                  <input
                    id={rateLimitInputId}
                    type="text"
                    className={
                      rateLimitError
                        ? "settings-text-input is-mono is-invalid"
                        : "settings-text-input is-mono"
                    }
                    value={draft.downloadRateLimit ?? ""}
                    onChange={(event) =>
                      setDraft((prev) => ({
                        ...prev,
                        downloadRateLimit: event.target.value || null,
                      }))
                    }
                    placeholder="Kosongkan untuk tanpa batas (contoh: 2M, 500K, 5.5M)"
                    aria-invalid={Boolean(rateLimitError)}
                    aria-describedby={
                      rateLimitError ? rateLimitErrorId : undefined
                    }
                    spellCheck={false}
                  />
                  {draft.downloadRateLimit ? (
                    <button
                      type="button"
                      className="btn-secondary settings-inline-clear-btn"
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          downloadRateLimit: null,
                        }))
                      }
                      aria-label="Hapus batas kecepatan unduhan"
                      title="Tanpa batas"
                    >
                      <CloseIcon className="settings-btn-icon" />
                    </button>
                  ) : null}
                </div>

                <div
                  className="settings-chip-row"
                  aria-label="Preset batas kecepatan unduhan"
                >
                  {RATE_LIMIT_CHIPS.map((chip) => {
                    const active =
                      normalizeRateLimitClient(draft.downloadRateLimit) ===
                      chip.value;
                    return (
                      <button
                        key={chip.label}
                        type="button"
                        className={
                          active ? "settings-chip is-active" : "settings-chip"
                        }
                        onClick={() =>
                          setDraft((prev) => ({
                            ...prev,
                            downloadRateLimit: chip.value,
                          }))
                        }
                      >
                        {chip.label}
                      </button>
                    );
                  })}
                </div>

                {rateLimitError ? (
                  <p
                    id={rateLimitErrorId}
                    className="settings-field-error"
                    role="alert"
                  >
                    {rateLimitError}
                  </p>
                ) : (
                  <p className="settings-field-hint">
                    Mendukung angka positif dengan satuan <code>B</code>,{" "}
                    <code>K</code>, <code>M</code>, atau <code>G</code> per
                    detik (mis. <code>500K</code>, <code>2M</code>,{" "}
                    <code>5.5M</code>). Kosongkan untuk kecepatan penuh.
                  </p>
                )}
              </div>

              <div className="settings-field-group">
                <div className="settings-field-label-row">
                  <label
                    htmlFor={proxyUrlInputId}
                    className="settings-field-label"
                  >
                    URL Proxy Opsional (<code>--proxy</code>)
                  </label>
                  <span
                    className={
                      draft.proxyUrl?.trim()
                        ? "settings-origin-tag is-custom"
                        : "settings-origin-tag"
                    }
                  >
                    {draft.proxyUrl?.trim() ? "Proxy Aktif" : "Koneksi Langsung"}
                  </span>
                </div>

                <div className="settings-input-with-clear">
                  <input
                    id={proxyUrlInputId}
                    type="text"
                    className={
                      proxyUrlError
                        ? "settings-text-input is-mono is-invalid"
                        : "settings-text-input is-mono"
                    }
                    value={draft.proxyUrl ?? ""}
                    onChange={(event) =>
                      setDraft((prev) => ({
                        ...prev,
                        proxyUrl: event.target.value || null,
                      }))
                    }
                    placeholder="http://127.0.0.1:8080 atau socks5://127.0.0.1:1080"
                    aria-invalid={Boolean(proxyUrlError)}
                    aria-describedby={proxyUrlError ? proxyUrlErrorId : undefined}
                    spellCheck={false}
                  />
                  {draft.proxyUrl ? (
                    <button
                      type="button"
                      className="btn-secondary settings-inline-clear-btn"
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          proxyUrl: null,
                        }))
                      }
                      aria-label="Bersihkan URL proxy"
                      title="Bersihkan"
                    >
                      <CloseIcon className="settings-btn-icon" />
                      <span>Bersihkan</span>
                    </button>
                  ) : null}
                </div>

                {proxyUrlError ? (
                  <p
                    id={proxyUrlErrorId}
                    className="settings-field-error"
                    role="alert"
                  >
                    {proxyUrlError}
                  </p>
                ) : (
                  <p className="settings-field-hint">
                    Mendukung skema <code>http://</code>, <code>https://</code>,{" "}
                    <code>socks4://</code>, <code>socks5://</code>, dan{" "}
                    <code>socks5h://</code> untuk inspeksi metadata, playlist,
                    dan unduhan konten publik non-DRM.
                  </p>
                )}
              </div>
            </div>
          </section>
        </div>
      )}
    </form>
  );
}
