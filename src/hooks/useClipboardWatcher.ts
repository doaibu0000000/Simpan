import { useCallback, useEffect, useRef, useState } from "react";
import { detectPlatformInBrowser } from "../lib/platformFallback";
import { detectPlatform, isTauriRuntime } from "../lib/tauri";
import type { ParsedPlatformUrl } from "../types";

export type ClipboardPermissionState =
  | "idle"
  | "granted"
  | "denied"
  | "unsupported";

export interface ClipboardSuggestion {
  rawText: string;
  parsed: ParsedPlatformUrl;
  detectedAtEpochMs: number;
}

export interface UseClipboardWatcherOptions {
  /** Strictly opt-in (default: false). Tidak pernah membaca clipboard saat `false`. */
  enabled: boolean;
  /** Interval pemeriksaan ringan saat jendela aktif & fokus (ms). Default: 2200. */
  pollIntervalMs?: number;
  /** URL ternormalisasi yang baru saja diisi pengguna agar tidak ditawarkan ulang. */
  ignoreUrl?: string | null;
}

const DEFAULT_POLL_INTERVAL_MS = 2200;
const MAX_CLIPBOARD_SCAN_LENGTH = 2048;
const INVISIBLE_UNICODE_RE = /[\u200B-\u200F\u2060\uFEFF]/g;
const LEADING_SHARE_PREFIX_RE = /^(?:url|link|tautan)\s*:\s*/i;
const LEADING_WRAPPER_RE = /^[<([{"'«“]+/;
const TRAILING_PUNCTUATION_RE = /[.,;!?)\]}'"»”>]+$/;
const INLINE_URL_RE = /https?:\/\/[^\s<>"'`]+/i;

/**
 * Mengekstrak satu kandidat URL publik dari teks clipboard secara aman.
 * - Menghapus karakter Unicode zero-width/BOM (sering muncul di share-sheet mobile)
 *   dan awalan umum seperti `URL:` / `Link:`.
 * - Mengabaikan teks kosong, paragraf panjang (>2048 karakter), dan teks multi-baris
 *   (agar tidak mengganggu potongan kode atau daftar batch).
 * - Mendukung tautan langsung maupun teks share-sheet 1 baris seperti
 *   `"Lihat video ini https://vt.tiktok.com/ZSN..."`.
 */
export function extractCandidateClipboardUrl(rawText: string): string | null {
  const sanitized = rawText.replace(INVISIBLE_UNICODE_RE, "").trim();
  if (!sanitized || sanitized.length > MAX_CLIPBOARD_SCAN_LENGTH) {
    return null;
  }

  // Abaikan teks multi-baris agar tidak memicu false-positive pada snippet/batch.
  if (/[\r\n]/.test(sanitized)) {
    return null;
  }

  const trimmed = sanitized.replace(LEADING_SHARE_PREFIX_RE, "").trim();
  if (!trimmed) {
    return null;
  }

  // Jika teks tidak mengandung spasi, bersihkan pembungkus sudut & tanda baca akhir.
  if (!/\s/.test(trimmed)) {
    const cleaned = trimmed
      .replace(LEADING_WRAPPER_RE, "")
      .replace(/^<+|>+$/g, "")
      .replace(TRAILING_PUNCTUATION_RE, "");
    return cleaned || null;
  }

  // Dukung pesan berbagi 1 baris dari aplikasi mobile yang memuat 1 URL HTTP(S).
  const match = trimmed.match(INLINE_URL_RE);
  if (!match) {
    return null;
  }

  const cleaned = match[0].replace(TRAILING_PUNCTUATION_RE, "");
  return cleaned || null;
}

/**
 * Hook detektor tautan clipboard opt-in (mati secara default demi privasi).
 *
 * Saat diaktifkan:
 * - Hanya membaca clipboard ketika tab/jendela sedang terlihat dan fokus.
 * - Menyaring teks dengan parser lokal cepat terlebih dahulu sehingga teks non-URL
 *   atau domain lain langsung dibuang tanpa memanggil backend Rust.
 * - Mengingat tautan yang sudah diterima atau diabaikan selama sesi agar tidak
 *   menawarkan ulang tautan yang sama berulang kali.
 */
export function useClipboardWatcher({
  enabled,
  pollIntervalMs = DEFAULT_POLL_INTERVAL_MS,
  ignoreUrl = null,
}: UseClipboardWatcherOptions) {
  const [suggestion, setSuggestion] = useState<ClipboardSuggestion | null>(
    null,
  );
  const [permissionState, setPermissionState] =
    useState<ClipboardPermissionState>("idle");
  const [isChecking, setIsChecking] = useState<boolean>(false);

  const inFlightRef = useRef<boolean>(false);
  const checkSeqRef = useRef<number>(0);
  const suggestionRef = useRef<ClipboardSuggestion | null>(null);
  const lastScannedTextRef = useRef<string | null>(null);
  const dismissedNormalizedUrlsRef = useRef<Set<string>>(new Set());
  const ignoreUrlRef = useRef<string | null>(ignoreUrl);

  const updateSuggestion = useCallback((next: ClipboardSuggestion | null) => {
    suggestionRef.current = next;
    setSuggestion(next);
  }, []);

  useEffect(() => {
    ignoreUrlRef.current = ignoreUrl;
    if (ignoreUrl) {
      dismissedNormalizedUrlsRef.current.add(ignoreUrl);
      if (suggestionRef.current?.parsed.normalizedUrl === ignoreUrl) {
        updateSuggestion(null);
      }
    }
  }, [ignoreUrl, updateSuggestion]);

  // Saat dimatikan, bersihkan saran aktif & reset status izin tanpa menyentuh clipboard.
  useEffect(() => {
    if (!enabled) {
      checkSeqRef.current += 1;
      inFlightRef.current = false;
      updateSuggestion(null);
      setPermissionState("idle");
      setIsChecking(false);
    }
  }, [enabled, updateSuggestion]);

  const inspectClipboardText = useCallback(
    async (rawText: string, forceScan: boolean) => {
      if (!forceScan && rawText === lastScannedTextRef.current) {
        return;
      }
      lastScannedTextRef.current = rawText;

      const candidate = extractCandidateClipboardUrl(rawText);
      if (!candidate) {
        return;
      }

      // Filter cepat di sisi klien agar konten clipboard biasa tidak pernah dikirim ke IPC.
      const quickCheck = detectPlatformInBrowser(candidate);
      if (!quickCheck.supported || !quickCheck.parsed) {
        return;
      }

      const seq = ++checkSeqRef.current;
      let resolved: ParsedPlatformUrl = quickCheck.parsed;

      if (isTauriRuntime()) {
        try {
          const backendResp = await detectPlatform(candidate);
          if (seq !== checkSeqRef.current) return;
          if (!backendResp.supported || !backendResp.parsed) {
            return;
          }
          resolved = backendResp.parsed;
        } catch {
          if (seq !== checkSeqRef.current) return;
          // Tetap gunakan hasil parser lokal jika IPC sedang sibuk.
        }
      }

      if (seq !== checkSeqRef.current) return;

      const normalized = resolved.normalizedUrl;
      if (
        normalized === ignoreUrlRef.current ||
        dismissedNormalizedUrlsRef.current.has(normalized)
      ) {
        return;
      }

      updateSuggestion({
        rawText: candidate,
        parsed: resolved,
        detectedAtEpochMs: Date.now(),
      });
    },
    [updateSuggestion],
  );

  const checkNow = useCallback(
    async (options?: { force?: boolean; requireFocus?: boolean }) => {
      if (!enabled || inFlightRef.current) {
        return;
      }

      const requireFocus = options?.requireFocus ?? false;
      if (typeof document !== "undefined") {
        if (document.visibilityState !== "visible") {
          return;
        }
        if (requireFocus && !document.hasFocus()) {
          return;
        }
      }

      if (
        typeof navigator === "undefined" ||
        !navigator.clipboard ||
        typeof navigator.clipboard.readText !== "function"
      ) {
        setPermissionState("unsupported");
        return;
      }

      inFlightRef.current = true;
      setIsChecking(true);

      try {
        const text = await navigator.clipboard.readText();
        setPermissionState("granted");
        await inspectClipboardText(text, Boolean(options?.force));
      } catch {
        setPermissionState("denied");
      } finally {
        inFlightRef.current = false;
        setIsChecking(false);
      }
    },
    [enabled, inspectClipboardText],
  );

  // Periksa sekali saat pengguna baru mengaktifkan detektor, lalu pada event focus & visibility.
  useEffect(() => {
    if (!enabled) {
      return;
    }

    lastScannedTextRef.current = null;
    void checkNow({ force: true, requireFocus: false });

    const handleWindowFocus = () => {
      void checkNow({ requireFocus: false });
    };

    const handleVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        void checkNow({ requireFocus: false });
      }
    };

    window.addEventListener("focus", handleWindowFocus);
    document.addEventListener("visibilitychange", handleVisibilityChange);

    return () => {
      window.removeEventListener("focus", handleWindowFocus);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    };
  }, [checkNow, enabled]);

  // Polling ringan hanya ketika aktif, izin belum ditolak/unsupported, dan jendela fokus.
  useEffect(() => {
    if (
      !enabled ||
      permissionState === "denied" ||
      permissionState === "unsupported"
    ) {
      return;
    }

    const intervalId = window.setInterval(() => {
      void checkNow({ requireFocus: true });
    }, Math.max(1200, pollIntervalMs));

    return () => window.clearInterval(intervalId);
  }, [checkNow, enabled, permissionState, pollIntervalMs]);

  const dismissSuggestion = useCallback(() => {
    const current = suggestionRef.current;
    if (current) {
      dismissedNormalizedUrlsRef.current.add(current.parsed.normalizedUrl);
    }
    updateSuggestion(null);
  }, [updateSuggestion]);

  const acceptSuggestion = useCallback((): ClipboardSuggestion | null => {
    const current = suggestionRef.current;
    if (!current) {
      return null;
    }
    dismissedNormalizedUrlsRef.current.add(current.parsed.normalizedUrl);
    updateSuggestion(null);
    return current;
  }, [updateSuggestion]);

  const clearDismissedHistory = useCallback(() => {
    dismissedNormalizedUrlsRef.current.clear();
    lastScannedTextRef.current = null;
  }, []);

  return {
    suggestion,
    permissionState,
    isChecking,
    dismissSuggestion,
    acceptSuggestion,
    checkNow,
    clearDismissedHistory,
  };
}
