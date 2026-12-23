import { type FormEvent, useEffect, useId, useMemo, useRef, useState } from "react";
import { detectBatchPlatformsInBrowser } from "../lib/platformFallback";
import { detectBatchPlatforms, isTauriRuntime } from "../lib/tauri";
import {
  PLATFORM_LIST,
  type BatchInvalidItem,
  type BatchParsedItem,
  type BatchUrlParseReport,
  type DownloadQualityPreset,
  type Platform,
  type PlatformMeta,
} from "../types";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  ClipboardIcon,
  CloseIcon,
  ListPlusIcon,
} from "./Icons";

const BATCH_DETECT_DEBOUNCE_MS = 220;

const PLATFORM_META_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

interface BatchPresetItem {
  id: string;
  label: string;
  extension: string;
  mode: "video" | "audio";
  preset: DownloadQualityPreset;
}

const BATCH_PRESET_OPTIONS: readonly BatchPresetItem[] = [
  {
    id: "best",
    label: "Terbaik",
    extension: "mp4",
    mode: "video",
    preset: { type: "best" },
  },
  {
    id: "p1080",
    label: "1080p",
    extension: "mp4",
    mode: "video",
    preset: { type: "p1080" },
  },
  {
    id: "p720",
    label: "720p",
    extension: "mp4",
    mode: "video",
    preset: { type: "p720" },
  },
  {
    id: "p480",
    label: "480p",
    extension: "mp4",
    mode: "video",
    preset: { type: "p480" },
  },
  {
    id: "audio_mp3",
    label: "Audio MP3",
    extension: "mp3",
    mode: "audio",
    preset: { type: "audio_mp3" },
  },
  {
    id: "audio_m4a",
    label: "Audio M4A",
    extension: "m4a",
    mode: "audio",
    preset: { type: "audio_m4a" },
  },
] as const;

export interface BatchEnqueueSubmission {
  validItems: BatchParsedItem[];
  invalidItems: BatchInvalidItem[];
  duplicateCount: number;
  preset: DownloadQualityPreset;
  presetLabel: string;
  extension: string;
  mode: "video" | "audio";
}

export interface BatchUrlInputProps {
  value: string;
  onChange: (nextValue: string) => void;
  onSubmitBatch: (submission: BatchEnqueueSubmission) => void;
  onDetectedPlatformsChange?: (platforms: Platform[]) => void;
  isSubmitting?: boolean;
  isDesktopRuntime?: boolean;
}

export function BatchUrlInput({
  value,
  onChange,
  onSubmitBatch,
  onDetectedPlatformsChange,
  isSubmitting = false,
  isDesktopRuntime = true,
}: BatchUrlInputProps) {
  const textareaId = useId();
  const [selectedPresetId, setSelectedPresetId] = useState<string>("best");
  const [report, setReport] = useState<BatchUrlParseReport | null>(null);
  const [isParsing, setIsParsing] = useState(false);
  const [usedFallback, setUsedFallback] = useState(false);
  const [clipboardMessage, setClipboardMessage] = useState<string | null>(null);

  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const requestSeqRef = useRef(0);

  const selectedPreset = useMemo(
    () =>
      BATCH_PRESET_OPTIONS.find((item) => item.id === selectedPresetId) ??
      BATCH_PRESET_OPTIONS[0],
    [selectedPresetId],
  );

  useEffect(() => {
    const trimmed = value.trim();
    const requestSeq = ++requestSeqRef.current;

    if (!trimmed) {
      setReport(null);
      setIsParsing(false);
      setUsedFallback(false);
      onDetectedPlatformsChange?.([]);
      return;
    }

    setIsParsing(true);

    const timer = window.setTimeout(async () => {
      try {
        if (isTauriRuntime()) {
          const parsedReport = await detectBatchPlatforms(value);
          if (requestSeq !== requestSeqRef.current) return;
          setReport(parsedReport);
          setUsedFallback(false);
          const uniquePlatforms = Array.from(
            new Set(parsedReport.valid.map((item) => item.parsed.platform)),
          );
          onDetectedPlatformsChange?.(uniquePlatforms);
        } else {
          const fallbackReport = detectBatchPlatformsInBrowser(value);
          if (requestSeq !== requestSeqRef.current) return;
          setReport(fallbackReport);
          setUsedFallback(true);
          const uniquePlatforms = Array.from(
            new Set(fallbackReport.valid.map((item) => item.parsed.platform)),
          );
          onDetectedPlatformsChange?.(uniquePlatforms);
        }
      } catch {
        const fallbackReport = detectBatchPlatformsInBrowser(value);
        if (requestSeq !== requestSeqRef.current) return;
        setReport(fallbackReport);
        setUsedFallback(true);
        const uniquePlatforms = Array.from(
          new Set(fallbackReport.valid.map((item) => item.parsed.platform)),
        );
        onDetectedPlatformsChange?.(uniquePlatforms);
      } finally {
        if (requestSeq === requestSeqRef.current) {
          setIsParsing(false);
        }
      }
    }, BATCH_DETECT_DEBOUNCE_MS);

    return () => window.clearTimeout(timer);
  }, [value, onDetectedPlatformsChange]);

  const platformBreakdown = useMemo(() => {
    if (!report || report.valid.length === 0) return [];
    const counts = new Map<Platform, number>();
    for (const item of report.valid) {
      counts.set(item.parsed.platform, (counts.get(item.parsed.platform) ?? 0) + 1);
    }
    return Array.from(counts.entries()).map(([platform, count]) => ({
      platform,
      count,
      meta: PLATFORM_META_MAP.get(platform) ?? null,
    }));
  }, [report]);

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
      textareaRef.current?.focus();
      return;
    }

    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (!text) {
        setClipboardMessage(
          "Clipboard masih kosong. Salin beberapa tautan video terlebih dahulu lalu coba lagi.",
        );
        textareaRef.current?.focus();
        return;
      }

      const nextValue = value.trim() ? `${value.trimEnd()}\n${text}` : text;
      onChange(nextValue);
      textareaRef.current?.focus();
    } catch {
      setClipboardMessage(
        "Izin baca clipboard ditolak oleh browser/sistem. Silakan tempel tautan secara manual dengan Ctrl+V.",
      );
      textareaRef.current?.focus();
    }
  }

  function handleClear() {
    onChange("");
    setReport(null);
    setClipboardMessage(null);
    setIsParsing(false);
    setUsedFallback(false);
    onDetectedPlatformsChange?.([]);
    textareaRef.current?.focus();
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!report || report.valid.length === 0 || isParsing || isSubmitting) {
      return;
    }

    onSubmitBatch({
      validItems: report.valid,
      invalidItems: report.invalid,
      duplicateCount: report.duplicateCount,
      preset: selectedPreset.preset,
      presetLabel: selectedPreset.label,
      extension: selectedPreset.extension,
      mode: selectedPreset.mode,
    });
  }

  const hasInput = value.trim().length > 0;
  const validCount = report?.valid.length ?? 0;
  const invalidCount = report?.invalid.length ?? 0;
  const duplicateCount = report?.duplicateCount ?? 0;
  const canSubmit = validCount > 0 && !isParsing && !isSubmitting;

  return (
    <form className="batch-url-form" onSubmit={handleSubmit} noValidate>
      <div className="batch-url-box">
        <div className="batch-url-box-header">
          <label htmlFor={textareaId} className="batch-url-label">
            <ListPlusIcon className="btn-icon-sm" />
            <span>Daftar Tautan Batch (1 tautan per baris)</span>
          </label>

          <div className="batch-url-toolbar">
            <button
              type="button"
              className="secondary-btn inline-btn batch-url-tool-btn"
              onClick={handlePasteClick}
              disabled={isSubmitting}
            >
              <ClipboardIcon className="btn-icon-sm" />
              <span>{hasInput ? "Tambah Tempel" : "Tempel"}</span>
            </button>

            {hasInput ? (
              <button
                type="button"
                className="secondary-btn inline-btn batch-url-tool-btn"
                onClick={handleClear}
                disabled={isSubmitting}
              >
                <CloseIcon className="btn-icon-sm" />
                <span>Bersihkan</span>
              </button>
            ) : null}
          </div>
        </div>

        <textarea
          ref={textareaRef}
          id={textareaId}
          className="batch-url-textarea"
          rows={5}
          spellCheck={false}
          value={value}
          onChange={(event) => {
            onChange(event.target.value);
            if (clipboardMessage) setClipboardMessage(null);
          }}
          placeholder={
            "https://youtu.be/dQw4w9WgXcQ\nhttps://www.tiktok.com/@creator/video/7345678901234567890\nhttps://www.instagram.com/reel/C8xYz12AbCd/\n# Baris diawali '#' diabaikan sebagai komentar"
          }
          aria-label="Daftar tautan video publik per baris"
        />
      </div>

      {clipboardMessage ? (
        <div className="smart-url-feedback is-warning" role="status">
          <AlertTriangleIcon className="smart-url-feedback-icon" />
          <span>{clipboardMessage}</span>
        </div>
      ) : null}

      {hasInput && isParsing ? (
        <div className="smart-url-feedback is-detecting" role="status">
          <span>Memeriksa &amp; mendeduplikasi daftar tautan...</span>
        </div>
      ) : null}

      {report && !isParsing && hasInput ? (
        <div className="batch-summary-card" role="status" aria-live="polite">
          <div className="batch-summary-chips">
            <span
              className={`result-chip ${validCount > 0 ? "is-ready" : "is-neutral"}`}
            >
              <CheckCircleIcon className="btn-icon-sm" />
              <span>{validCount} Siap Diantrekan</span>
            </span>

            {duplicateCount > 0 ? (
              <span className="result-chip is-neutral">
                {duplicateCount} Duplikat dilewati
              </span>
            ) : null}

            {invalidCount > 0 ? (
              <span className="result-chip is-warning-chip">
                <AlertTriangleIcon className="btn-icon-sm" />
                <span>{invalidCount} Tidak valid</span>
              </span>
            ) : null}

            {usedFallback ? (
              <span className="result-chip is-neutral">Preview Lokal</span>
            ) : null}
          </div>

          {platformBreakdown.length > 0 ? (
            <div className="batch-platform-breakdown">
              {platformBreakdown.map(({ platform, count, meta }) => (
                <span key={platform} className="detected-platform-badge">
                  <span
                    className="dot"
                    style={{ backgroundColor: meta?.color ?? "var(--accent)" }}
                    aria-hidden="true"
                  />
                  <span>
                    {meta?.name ?? platform} ({count})
                  </span>
                </span>
              ))}
            </div>
          ) : null}

          {report.invalid.length > 0 ? (
            <div className="batch-invalid-list" role="alert">
              <strong className="batch-invalid-title">
                Baris yang dilewati ({report.invalid.length}):
              </strong>
              <ul>
                {report.invalid.slice(0, 6).map((item) => (
                  <li key={`${item.lineNumber}-${item.rawUrl}`}>
                    <span className="batch-invalid-line">
                      Baris #{item.lineNumber}
                    </span>
                    <code className="batch-invalid-url" title={item.rawUrl}>
                      {item.rawUrl}
                    </code>
                    <span className="batch-invalid-msg">{item.message}</span>
                  </li>
                ))}
                {report.invalid.length > 6 ? (
                  <li className="batch-invalid-more">
                    +{report.invalid.length - 6} baris tidak valid lainnya...
                  </li>
                ) : null}
              </ul>
            </div>
          ) : null}
        </div>
      ) : null}

      <div className="batch-footer-bar">
        <div className="batch-preset-group" role="group" aria-label="Preset kualitas batch">
          <span className="batch-preset-caption">Kualitas Batch:</span>
          <div className="batch-preset-pills">
            {BATCH_PRESET_OPTIONS.map((option) => {
              const isSelected = option.id === selectedPreset.id;
              return (
                <button
                  key={option.id}
                  type="button"
                  className={`batch-preset-pill${isSelected ? " is-selected" : ""}`}
                  aria-pressed={isSelected}
                  onClick={() => setSelectedPresetId(option.id)}
                  disabled={isSubmitting}
                >
                  {option.label}
                </button>
              );
            })}
          </div>
        </div>

        <button
          type="submit"
          className="primary-btn inline-btn batch-submit-btn"
          disabled={!canSubmit}
        >
          <ListPlusIcon className="btn-icon-sm" />
          <span>
            {isSubmitting
              ? "Memasukkan ke Antrean..."
              : validCount > 0
                ? isDesktopRuntime
                  ? `Masukkan ${validCount} Tautan ke Antrean`
                  : `Simulasikan ${validCount} Unduhan`
                : "Masukkan ke Antrean"}
          </span>
        </button>
      </div>
    </form>
  );
}
