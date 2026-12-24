import { useEffect, useMemo, useState } from "react";
import { detectBatchPlatformsInBrowser } from "../lib/platformFallback";
import type { DownloadQualityPreset } from "../types";
import { CloseIcon, DownloadTrayIcon } from "./Icons";

export interface BatchModalProps {
  open: boolean;
  initialText?: string;
  isSubmitting?: boolean;
  onClose: () => void;
  onSubmit: (rawText: string, preset: DownloadQualityPreset) => void;
}

const PRESET_CHOICES: ReadonlyArray<{
  label: string;
  value: DownloadQualityPreset["type"];
  preset: DownloadQualityPreset;
}> = [
  { label: "Best Quality (MP4)", value: "best", preset: { type: "best" } },
  { label: "1080p Full HD", value: "p1080", preset: { type: "p1080" } },
  { label: "720p HD", value: "p720", preset: { type: "p720" } },
  { label: "480p SD", value: "p480", preset: { type: "p480" } },
  { label: "Audio MP3", value: "audio_mp3", preset: { type: "audio_mp3" } },
  { label: "Audio M4A", value: "audio_m4a", preset: { type: "audio_m4a" } },
];

export function BatchModal({
  open,
  initialText = "",
  isSubmitting = false,
  onClose,
  onSubmit,
}: BatchModalProps) {
  const [rawText, setRawText] = useState(initialText);
  const [presetKey, setPresetKey] =
    useState<DownloadQualityPreset["type"]>("best");

  useEffect(() => {
    if (open) {
      setRawText(initialText);
    }
  }, [open, initialText]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  const report = useMemo(() => detectBatchPlatformsInBrowser(rawText), [rawText]);

  if (!open) return null;

  const selectedPreset =
    PRESET_CHOICES.find((c) => c.value === presetKey)?.preset ?? {
      type: "best",
    };

  return (
    <div
      className="modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-label="Batch download"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="modal-card">
        <div className="modal-header">
          <h2 className="modal-title">Batch Download (Multi-URL)</h2>
          <button
            type="button"
            className="modal-close-btn"
            onClick={onClose}
            aria-label="Close batch modal"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>

        <div className="modal-body">
          <div className="field-group">
            <label className="field-label" htmlFor="batch-urls-textarea">
              Paste one public video link per line
            </label>
            <textarea
              id="batch-urls-textarea"
              className="field-textarea"
              placeholder={
                "https://www.youtube.com/watch?v=...\nhttps://www.tiktok.com/@user/video/...\nhttps://www.instagram.com/reel/..."
              }
              value={rawText}
              onChange={(e) => setRawText(e.target.value)}
              autoFocus
            />
            <span className="field-hint">
              {report.valid.length} valid
              {report.duplicateCount > 0
                ? ` · ${report.duplicateCount} duplicate skipped`
                : ""}
              {report.invalid.length > 0
                ? ` · ${report.invalid.length} unsupported`
                : ""}
            </span>
          </div>

          <div className="field-row">
            <label className="field-label" htmlFor="batch-preset-select">
              Quality preset
            </label>
            <select
              id="batch-preset-select"
              className="field-select"
              style={{ maxWidth: 220 }}
              value={presetKey}
              onChange={(e) =>
                setPresetKey(e.target.value as DownloadQualityPreset["type"])
              }
            >
              {PRESET_CHOICES.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="modal-footer">
          <button type="button" className="btn-secondary" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="btn-primary"
            disabled={report.valid.length === 0 || isSubmitting}
            onClick={() => onSubmit(rawText, selectedPreset)}
          >
            <DownloadTrayIcon className="btn-icon-sm" />
            <span>
              {isSubmitting
                ? "Queueing..."
                : `Download ${report.valid.length} ${
                    report.valid.length === 1 ? "link" : "links"
                  }`}
            </span>
          </button>
        </div>
      </div>
    </div>
  );
}
