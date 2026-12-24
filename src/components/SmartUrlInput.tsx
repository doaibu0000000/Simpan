import {
  type ClipboardEvent,
  type FormEvent,
  useEffect,
  useRef,
  useState,
} from "react";
import { detectPlatformInBrowser } from "../lib/platformFallback";
import { detectPlatform, isTauriRuntime } from "../lib/tauri";
import {
  PLATFORM_LIST,
  type ParsedPlatformUrl,
  type Platform,
  type PlatformDetectionResponse,
  type PlatformMeta,
} from "../types";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  ClipboardIcon,
  CloseIcon,
  LinkIcon,
  SearchIcon,
} from "./Icons";

const DETECT_DEBOUNCE_MS = 220;

const PLATFORM_META_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

function hasMultipleNonEmptyLines(rawText: string): boolean {
  const nonEmptyLines = rawText
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#"));
  return nonEmptyLines.length >= 2;
}

export interface SmartUrlInputProps {
  /** Callback saat pengguna menekan "Periksa Media" pada tautan valid (siap untuk Fase 3). */
  onInspectMedia?: (parsed: ParsedPlatformUrl) => void;
  /** Callback opsional saat platform terdeteksi berubah (mis. untuk highlight daftar platform). */
  onDetectedPlatformChange?: (platform: Platform | null) => void;
  /** Callback opsional saat hasil parsing URL lengkap berubah (mis. mendeteksi parameter playlist). */
  onDetectedParsedChange?: (parsed: ParsedPlatformUrl | null) => void;
  /** Callback opsional saat pengguna menempel >=2 baris URL agar otomatis beralih ke mode Batch. */
  onMultiLinePaste?: (rawText: string) => void;
  /** Permintaan eksternal untuk mengisi URL contoh (mis. dari modal Panduan Platform). */
  externalUrlRequest?: { url: string; seq: number } | null;
  /** Penanda urutan untuk memfokuskan kolom input URL lewat pintasan keyboard (`Ctrl+K` / `/`). */
  focusRequestSeq?: number;
  /** Status loading saat metadata media sedang diambil (digunakan oleh Fase 3). */
  isInspecting?: boolean;
}

export function SmartUrlInput({
  onInspectMedia,
  onDetectedPlatformChange,
  onDetectedParsedChange,
  onMultiLinePaste,
  externalUrlRequest = null,
  focusRequestSeq = 0,
  isInspecting = false,
}: SmartUrlInputProps) {
  const [rawUrl, setRawUrl] = useState("");
  const [detection, setDetection] = useState<PlatformDetectionResponse | null>(null);
  const [isDetecting, setIsDetecting] = useState(false);
  const [usedFallback, setUsedFallback] = useState(false);
  const [clipboardMessage, setClipboardMessage] = useState<string | null>(null);

  const inputRef = useRef<HTMLInputElement>(null);
  const requestSeqRef = useRef(0);
  const lastExternalSeqRef = useRef<number | null>(null);
  const lastFocusSeqRef = useRef<number>(focusRequestSeq);

  useEffect(() => {
    if (!externalUrlRequest) return;
    if (externalUrlRequest.seq === lastExternalSeqRef.current) return;
    lastExternalSeqRef.current = externalUrlRequest.seq;
    setRawUrl(externalUrlRequest.url);
    setClipboardMessage(null);
    inputRef.current?.focus();
  }, [externalUrlRequest]);

  useEffect(() => {
    if (focusRequestSeq <= 0 || focusRequestSeq === lastFocusSeqRef.current) {
      return;
    }
    lastFocusSeqRef.current = focusRequestSeq;
    inputRef.current?.focus();
    inputRef.current?.select();
  }, [focusRequestSeq]);

  useEffect(() => {
    const trimmed = rawUrl.trim();
    const requestSeq = ++requestSeqRef.current;

    if (!trimmed) {
      setDetection(null);
      setIsDetecting(false);
      setUsedFallback(false);
      onDetectedPlatformChange?.(null);
      onDetectedParsedChange?.(null);
      return;
    }

    setIsDetecting(true);

    const timer = window.setTimeout(async () => {
      try {
        if (isTauriRuntime()) {
          const response = await detectPlatform(trimmed);
          if (requestSeq !== requestSeqRef.current) return;
          setDetection(response);
          setUsedFallback(false);
          const resolved = response.supported && response.parsed ? response.parsed : null;
          onDetectedPlatformChange?.(resolved ? resolved.platform : null);
          onDetectedParsedChange?.(resolved);
        } else {
          const fallbackResponse = detectPlatformInBrowser(trimmed);
          if (requestSeq !== requestSeqRef.current) return;
          setDetection(fallbackResponse);
          setUsedFallback(true);
          const resolved =
            fallbackResponse.supported && fallbackResponse.parsed
              ? fallbackResponse.parsed
              : null;
          onDetectedPlatformChange?.(resolved ? resolved.platform : null);
          onDetectedParsedChange?.(resolved);
        }
      } catch {
        // Jika IPC gagal tak terduga, tetap beri feedback lewat fallback lokal.
        const fallbackResponse = detectPlatformInBrowser(trimmed);
        if (requestSeq !== requestSeqRef.current) return;
        setDetection(fallbackResponse);
        setUsedFallback(true);
        const resolved =
          fallbackResponse.supported && fallbackResponse.parsed
            ? fallbackResponse.parsed
            : null;
        onDetectedPlatformChange?.(resolved ? resolved.platform : null);
        onDetectedParsedChange?.(resolved);
      } finally {
        if (requestSeq === requestSeqRef.current) {
          setIsDetecting(false);
        }
      }
    }, DETECT_DEBOUNCE_MS);

    return () => window.clearTimeout(timer);
  }, [rawUrl, onDetectedPlatformChange, onDetectedParsedChange]);

  async function handlePasteClick() {
    setClipboardMessage(null);

    if (
      typeof navigator === "undefined" ||
      !navigator.clipboard ||
      typeof navigator.clipboard.readText !== "function"
    ) {
      setClipboardMessage(
        "Akses clipboard otomatis tidak tersedia di lingkungan ini. Tempel manual dengan Ctrl+V.",
      );
      inputRef.current?.focus();
      return;
    }

    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (!text) {
        setClipboardMessage(
          "Clipboard masih kosong. Salin tautan video terlebih dahulu lalu coba lagi.",
        );
        inputRef.current?.focus();
        return;
      }

      if (onMultiLinePaste && hasMultipleNonEmptyLines(text)) {
        onMultiLinePaste(text);
        return;
      }

      setRawUrl(text);
      inputRef.current?.focus();
    } catch {
      setClipboardMessage(
        "Izin baca clipboard ditolak oleh browser/sistem. Silakan tempel tautan secara manual dengan Ctrl+V.",
      );
      inputRef.current?.focus();
    }
  }

  function handleInputPaste(event: ClipboardEvent<HTMLInputElement>) {
    if (!onMultiLinePaste) return;
    const pasted = event.clipboardData?.getData("text") ?? "";
    if (hasMultipleNonEmptyLines(pasted)) {
      event.preventDefault();
      onMultiLinePaste(pasted.trim());
    }
  }

  function handleClear() {
    setRawUrl("");
    setDetection(null);
    setClipboardMessage(null);
    setIsDetecting(false);
    setUsedFallback(false);
    onDetectedPlatformChange?.(null);
    onDetectedParsedChange?.(null);
    inputRef.current?.focus();
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (detection?.supported && detection.parsed && !isDetecting && !isInspecting) {
      onInspectMedia?.(detection.parsed);
    }
  }

  const parsed = detection?.supported ? detection.parsed : null;
  const platformMeta = parsed ? PLATFORM_META_MAP.get(parsed.platform) ?? null : null;
  const hasInput = rawUrl.trim().length > 0;
  const isError = Boolean(hasInput && !isDetecting && detection && !detection.supported);
  const canInspect = Boolean(parsed && !isDetecting && !isInspecting);
  const feedbackId = isError ? "smart-url-error" : parsed ? "smart-url-result" : undefined;

  const showPlaylistChip = Boolean(
    parsed && (parsed.hasPlaylist || parsed.kindHint === "playlist"),
  );
  const showCarouselChip = Boolean(parsed && parsed.kindHint === "carousel");
  const showShortLinkChip = Boolean(parsed && parsed.isShortLink);

  return (
    <form className="smart-url-form" onSubmit={handleSubmit} noValidate>
      <div
        className={`smart-url-bar${parsed ? " is-valid" : ""}${isError ? " is-invalid" : ""}`}
      >
        <div className="smart-url-input-wrap">
          <LinkIcon className="smart-url-leading-icon" />
          <input
            ref={inputRef}
            type="url"
            inputMode="url"
            autoComplete="off"
            spellCheck={false}
            className="smart-url-field"
            value={rawUrl}
            onChange={(event) => {
              setRawUrl(event.target.value);
              if (clipboardMessage) setClipboardMessage(null);
            }}
            onPaste={handleInputPaste}
            onKeyDown={(event) => {
              if (event.key === "Escape" && hasInput) {
                event.preventDefault();
                handleClear();
              }
            }}
            placeholder="Tempel tautan YouTube, TikTok, Instagram, Facebook, X, Pinterest, atau Threads..."
            aria-label="Tautan video atau audio publik"
            aria-keyshortcuts="Control+K /"
            aria-invalid={isError}
            aria-describedby={feedbackId}
          />
          {hasInput ? (
            <button
              type="button"
              className="smart-url-clear-btn"
              onClick={handleClear}
              aria-label="Bersihkan tautan"
              aria-keyshortcuts="Escape"
              title="Bersihkan (Esc)"
            >
              <CloseIcon className="btn-icon-sm" />
            </button>
          ) : null}
        </div>

        <div className="smart-url-controls">
          <button
            type="button"
            className="secondary-btn inline-btn smart-url-btn"
            onClick={handlePasteClick}
            title="Tempel tautan dari clipboard (Ctrl+V)"
          >
            <ClipboardIcon className="btn-icon-sm" />
            <span>Tempel</span>
          </button>

          <button
            type="submit"
            className="primary-btn inline-btn smart-url-btn"
            aria-keyshortcuts="Enter"
            title="Periksa metadata & format media (Enter)"
            disabled={!canInspect}
          >
            <SearchIcon className="btn-icon-sm" />
            <span>{isInspecting ? "Memeriksa..." : "Periksa Media"}</span>
          </button>
        </div>
      </div>

      {clipboardMessage ? (
        <div className="smart-url-feedback is-warning" role="status">
          <AlertTriangleIcon className="smart-url-feedback-icon" />
          <span>{clipboardMessage}</span>
        </div>
      ) : null}

      {hasInput && isDetecting ? (
        <div className="smart-url-feedback is-detecting" role="status">
          <span>Mendeteksi platform &amp; menormalisasi tautan...</span>
        </div>
      ) : null}

      {parsed && platformMeta && !isDetecting ? (
        <div
          id="smart-url-result"
          className="smart-url-result"
          role="status"
          aria-live="polite"
        >
          <div className="smart-url-result-top">
            <span className="detected-platform-badge">
              <span
                className="dot"
                style={{ backgroundColor: platformMeta.color }}
                aria-hidden="true"
              />
              <span>{platformMeta.name}</span>
            </span>

            <span className="result-chip is-ready">
              <CheckCircleIcon className="btn-icon-sm" />
              <span>Tautan Valid</span>
            </span>

            {showPlaylistChip ? (
              <span className="result-chip is-accent">Playlist</span>
            ) : null}

            {showCarouselChip ? (
              <span className="result-chip is-accent">Carousel</span>
            ) : null}

            {showShortLinkChip ? (
              <span className="result-chip is-neutral">Short Link</span>
            ) : null}

            {usedFallback ? (
              <span className="result-chip is-neutral">Preview Lokal</span>
            ) : null}

            {canInspect ? (
              <span className="smart-url-enter-hint">
                Tekan <kbd>Enter</kbd> untuk periksa
              </span>
            ) : null}
          </div>

          <div className="normalized-url-row">
            <span className="normalized-url-label">URL ternormalisasi:</span>
            <code className="normalized-url-value" title={parsed.normalizedUrl}>
              {parsed.normalizedUrl}
            </code>
          </div>
        </div>
      ) : null}

      {isError && detection?.message ? (
        <div id="smart-url-error" className="smart-url-feedback is-error" role="alert">
          <AlertTriangleIcon className="smart-url-feedback-icon" />
          <span>{detection.message}</span>
        </div>
      ) : null}
    </form>
  );
}
