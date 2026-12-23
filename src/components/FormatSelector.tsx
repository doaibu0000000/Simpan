import { type KeyboardEvent, useEffect, useId, useMemo, useRef, useState } from "react";
import { formatBytes } from "../lib/formatters";
import type {
  DownloadQualityPreset,
  FormatOption,
  MediaInfo,
  QualityPresetOption,
} from "../types";
import { CheckCircleIcon, DownloadIcon, FilmIcon, MusicIcon, SlidersIcon } from "./Icons";

export type FormatSelectionMode = "video" | "audio";

export interface FormatSelection {
  mode: FormatSelectionMode;
  preset: DownloadQualityPreset;
  label: string;
  extension: string;
  estimatedFilesizeBytes: number | null;
}

export interface FormatSelectorProps {
  media: MediaInfo;
  presets: readonly QualityPresetOption[];
  disabled?: boolean;
  confirmLabel?: string;
  onConfirmSelection?: (selection: FormatSelection) => void;
}

function presetKey(preset: DownloadQualityPreset): string {
  return preset.type === "custom" ? `custom:${preset.formatId}` : preset.type;
}

function buildFallbackPresets(mode: FormatSelectionMode): QualityPresetOption[] {
  if (mode === "audio") {
    return [
      {
        preset: { type: "audio_m4a" },
        label: "Audio M4A",
        description: "Ekstrak audio saja ke format M4A (AAC)",
        resolution: null,
        extension: "m4a",
        isAudioOnly: true,
        estimatedFilesizeBytes: null,
        matchedFormatId: null,
      },
      {
        preset: { type: "audio_mp3" },
        label: "Audio MP3",
        description: "Ekstrak audio saja ke format MP3 via FFmpeg",
        resolution: null,
        extension: "mp3",
        isAudioOnly: true,
        estimatedFilesizeBytes: null,
        matchedFormatId: null,
      },
    ];
  }

  return [
    {
      preset: { type: "best" },
      label: "Kualitas Terbaik",
      description: "Otomatis memilih video & audio kualitas tertinggi",
      resolution: null,
      extension: "mp4",
      isAudioOnly: false,
      estimatedFilesizeBytes: null,
      matchedFormatId: null,
    },
  ];
}

export function FormatSelector({
  media,
  presets,
  disabled = false,
  confirmLabel = "Mulai Unduhan",
  onConfirmSelection,
}: FormatSelectorProps) {
  const videoPresets = useMemo(() => {
    const filtered = presets.filter((item) => !item.isAudioOnly);
    return filtered.length > 0 ? filtered : buildFallbackPresets("video");
  }, [presets]);

  const audioPresets = useMemo(() => {
    const filtered = presets.filter((item) => item.isAudioOnly);
    return filtered.length > 0 ? filtered : buildFallbackPresets("audio");
  }, [presets]);

  const videoFormats = useMemo(
    () => media.formats.filter((item) => !item.isAudioOnly),
    [media.formats],
  );
  const audioFormats = useMemo(
    () => media.formats.filter((item) => item.isAudioOnly),
    [media.formats],
  );

  const defaultMode: FormatSelectionMode =
    media.kind === "audio" && videoFormats.length === 0 ? "audio" : "video";

  const [mode, setMode] = useState<FormatSelectionMode>(defaultMode);
  const [selectedPresetKey, setSelectedPresetKey] = useState<string>(() =>
    presetKey((defaultMode === "audio" ? audioPresets : videoPresets)[0].preset),
  );
  const [customFormatId, setCustomFormatId] = useState<string>("");

  const instanceId = useId();
  const presetButtonRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const selectId = `${instanceId}-exact-format`;
  const panelId = `${instanceId}-preset-panel`;
  const videoTabId = `${instanceId}-tab-video`;
  const audioTabId = `${instanceId}-tab-audio`;

  useEffect(() => {
    const nextMode: FormatSelectionMode =
      media.kind === "audio" && videoFormats.length === 0 ? "audio" : "video";
    const nextList = nextMode === "audio" ? audioPresets : videoPresets;
    setMode(nextMode);
    setSelectedPresetKey(presetKey(nextList[0].preset));
    setCustomFormatId("");
  }, [media.id, media.kind, videoFormats.length, audioPresets, videoPresets]);

  const activePresets = mode === "audio" ? audioPresets : videoPresets;
  const activeFormats: readonly FormatOption[] =
    mode === "audio" ? audioFormats : videoFormats;

  const selectedPreset =
    activePresets.find((item) => presetKey(item.preset) === selectedPresetKey) ??
    activePresets[0];

  const selectedCustomFormat = customFormatId
    ? activeFormats.find((item) => item.formatId === customFormatId) ?? null
    : null;

  const currentSelection: FormatSelection = selectedCustomFormat
    ? {
        mode,
        preset: { type: "custom", formatId: selectedCustomFormat.formatId },
        label: selectedCustomFormat.label,
        extension: selectedCustomFormat.extension,
        estimatedFilesizeBytes: selectedCustomFormat.filesizeBytes,
      }
    : {
        mode,
        preset: selectedPreset.preset,
        label: selectedPreset.label,
        extension: selectedPreset.extension,
        estimatedFilesizeBytes: selectedPreset.estimatedFilesizeBytes,
      };

  const formattedSummarySize = formatBytes(currentSelection.estimatedFilesizeBytes);

  function handleModeChange(nextMode: FormatSelectionMode) {
    if (nextMode === mode) return;
    const nextList = nextMode === "audio" ? audioPresets : videoPresets;
    setMode(nextMode);
    setSelectedPresetKey(presetKey(nextList[0].preset));
    setCustomFormatId("");
  }

  function handlePresetSelect(option: QualityPresetOption) {
    setSelectedPresetKey(presetKey(option.preset));
    setCustomFormatId("");
  }

  function handlePresetKeyDown(
    event: KeyboardEvent<HTMLButtonElement>,
    currentIndex: number,
  ) {
    if (activePresets.length <= 1) return;

    let nextIndex: number | null = null;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      nextIndex = (currentIndex + 1) % activePresets.length;
    } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      nextIndex = (currentIndex - 1 + activePresets.length) % activePresets.length;
    } else if (event.key === "Home") {
      nextIndex = 0;
    } else if (event.key === "End") {
      nextIndex = activePresets.length - 1;
    }

    if (nextIndex === null) return;
    event.preventDefault();
    handlePresetSelect(activePresets[nextIndex]);
    presetButtonRefs.current[nextIndex]?.focus();
  }

  return (
    <div className="format-selector" aria-label="Pemilih kualitas dan format unduhan">
      <div className="format-selector-header">
        <div>
          <h4 className="format-selector-title">Pilih Kualitas &amp; Format</h4>
          <p className="format-selector-sub">
            Pilih mode Video (MP4/WebM) atau Audio Saja (MP3/M4A) sebelum mengunduh.
          </p>
        </div>

        <div className="format-mode-tabs" role="tablist" aria-label="Mode format media">
          <button
            type="button"
            role="tab"
            id={videoTabId}
            aria-selected={mode === "video"}
            aria-controls={panelId}
            className={`format-mode-btn${mode === "video" ? " is-active" : ""}`}
            onClick={() => handleModeChange("video")}
            disabled={disabled}
          >
            <FilmIcon className="btn-icon-sm" />
            <span>Video</span>
            <span className="format-mode-count" aria-label={`${videoPresets.length} opsi video`}>
              {videoPresets.length}
            </span>
          </button>

          <button
            type="button"
            role="tab"
            id={audioTabId}
            aria-selected={mode === "audio"}
            aria-controls={panelId}
            className={`format-mode-btn${mode === "audio" ? " is-active" : ""}`}
            onClick={() => handleModeChange("audio")}
            disabled={disabled}
          >
            <MusicIcon className="btn-icon-sm" />
            <span>Audio Saja</span>
            <span className="format-mode-count" aria-label={`${audioPresets.length} opsi audio`}>
              {audioPresets.length}
            </span>
          </button>
        </div>
      </div>

      <div
        id={panelId}
        role="tabpanel"
        aria-labelledby={mode === "video" ? videoTabId : audioTabId}
      >
        <div className="preset-grid" role="radiogroup" aria-label="Preset kualitas">
          {activePresets.map((option, index) => {
            const key = presetKey(option.preset);
            const isSelected = !selectedCustomFormat && key === presetKey(selectedPreset.preset);
            const isFocusable = isSelected || (Boolean(selectedCustomFormat) && index === 0);
            const sizeLabel = formatBytes(option.estimatedFilesizeBytes);

            return (
              <button
                key={key}
                ref={(node) => {
                  presetButtonRefs.current[index] = node;
                }}
                type="button"
                role="radio"
                aria-checked={isSelected}
                tabIndex={isFocusable ? 0 : -1}
                className={`preset-card${isSelected ? " is-selected" : ""}`}
                onClick={() => handlePresetSelect(option)}
                onKeyDown={(event) => handlePresetKeyDown(event, index)}
                disabled={disabled}
              >
                <div className="preset-card-top">
                  <span className="preset-card-label">{option.label}</span>
                  <span className="preset-ext-badge">{option.extension.toUpperCase()}</span>
                </div>
                <span className="preset-card-desc">{option.description}</span>
                <div className="preset-card-meta">
                  <span>{sizeLabel ? `Est. ${sizeLabel}` : "Ukuran otomatis"}</span>
                  {isSelected ? (
                    <CheckCircleIcon className="preset-check-icon" />
                  ) : null}
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {activeFormats.length > 0 ? (
        <div className="advanced-format-row">
          <label htmlFor={selectId} className="advanced-format-label">
            <SlidersIcon className="btn-icon-sm" />
            <span>Format spesifik (opsional):</span>
          </label>

          <select
            id={selectId}
            className="advanced-format-select"
            value={customFormatId}
            onChange={(event) => setCustomFormatId(event.target.value)}
            disabled={disabled}
          >
            <option value="">
              Otomatis sesuai preset ({selectedPreset.label})
            </option>
            {activeFormats.map((fmt) => {
              const sizeText = formatBytes(fmt.filesizeBytes);
              const muxTag =
                !fmt.isAudioOnly && !fmt.hasAudio
                  ? " • Mux FFmpeg"
                  : !fmt.isAudioOnly
                    ? " • Video+Audio"
                    : "";
              return (
                <option key={fmt.formatId} value={fmt.formatId}>
                  {fmt.label} [{fmt.formatId}]{muxTag}
                  {sizeText ? ` — ${sizeText}` : ""}
                </option>
              );
            })}
          </select>
        </div>
      ) : null}

      <div className="format-selector-footer">
        <div className="format-selection-summary">
          <span className="format-summary-kicker">Pilihan aktif</span>
          <div className="format-summary-value">
            <strong>{currentSelection.label}</strong>
            <span className="preset-ext-badge">
              {currentSelection.extension.toUpperCase()}
            </span>
            {formattedSummarySize ? (
              <span className="format-summary-size">Est. {formattedSummarySize}</span>
            ) : null}
          </div>
        </div>

        <button
          type="button"
          className="primary-btn inline-btn"
          disabled={disabled}
          onClick={() => onConfirmSelection?.(currentSelection)}
        >
          <DownloadIcon className="btn-icon-sm" />
          <span>{confirmLabel}</span>
        </button>
      </div>
    </div>
  );
}
