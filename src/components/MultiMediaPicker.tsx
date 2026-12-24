import { useEffect, useMemo, useState } from "react";
import { formatDuration } from "../lib/formatters";
import {
  PLATFORM_LIST,
  type CarouselMediaItem,
  type DownloadQualityPreset,
  type MediaInfo,
  type Platform,
  type PlatformMeta,
} from "../types";
import {
  CheckCircleIcon,
  CloseIcon,
  DownloadIcon,
  FilmIcon,
  ListPlusIcon,
  UserIcon,
} from "./Icons";

interface MultiMediaPresetOption {
  key: string;
  label: string;
  mode: "video" | "audio";
  preset: DownloadQualityPreset;
  extension: string;
}

const MULTI_MEDIA_PRESETS: readonly MultiMediaPresetOption[] = [
  {
    key: "best",
    label: "Terbaik",
    mode: "video",
    preset: { type: "best" },
    extension: "mp4",
  },
  {
    key: "p1080",
    label: "1080p",
    mode: "video",
    preset: { type: "p1080" },
    extension: "mp4",
  },
  {
    key: "p720",
    label: "720p",
    mode: "video",
    preset: { type: "p720" },
    extension: "mp4",
  },
  {
    key: "p480",
    label: "480p",
    mode: "video",
    preset: { type: "p480" },
    extension: "mp4",
  },
  {
    key: "audio_mp3",
    label: "Audio MP3",
    mode: "audio",
    preset: { type: "audio_mp3" },
    extension: "mp3",
  },
  {
    key: "audio_m4a",
    label: "Audio M4A",
    mode: "audio",
    preset: { type: "audio_m4a" },
    extension: "m4a",
  },
] as const;

const PLATFORM_META_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

function isSafeHttpUrl(value: string | null | undefined): boolean {
  if (!value) return false;
  try {
    const parsed = new URL(value);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export interface MultiMediaDownloadSubmission {
  media: MediaInfo;
  items: CarouselMediaItem[];
  playlistItemsSpec: string;
  mode: "video" | "audio";
  preset: DownloadQualityPreset;
  presetLabel: string;
  extension: string;
}

export interface MultiMediaPickerProps {
  media: MediaInfo;
  items: readonly CarouselMediaItem[];
  isSimulatedPreview?: boolean;
  isSubmitting?: boolean;
  onSubmitSelection: (submission: MultiMediaDownloadSubmission) => void;
  onClose?: () => void;
}

function MultiMediaThumb({
  item,
  platformName,
}: {
  item: CarouselMediaItem;
  platformName: string;
}) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [item.id, item.thumbnailUrl]);

  const showImg = isSafeHttpUrl(item.thumbnailUrl) && !imgFailed;
  const durationText = formatDuration(item.durationSeconds);

  return (
    <div className="multi-media-thumb" aria-hidden="true">
      {showImg ? (
        <img
          src={item.thumbnailUrl ?? undefined}
          alt=""
          className="multi-media-thumb-img"
          loading="lazy"
          referrerPolicy="no-referrer"
          onError={() => setImgFailed(true)}
        />
      ) : (
        <div className="multi-media-thumb-fallback">
          <FilmIcon className="multi-media-thumb-icon" />
          <span>{platformName}</span>
        </div>
      )}

      <span className="multi-media-index-badge">#{item.index}</span>

      {durationText ? (
        <span className="multi-media-duration-badge">{durationText}</span>
      ) : null}
    </div>
  );
}

export function MultiMediaPicker({
  media,
  items,
  isSimulatedPreview = false,
  isSubmitting = false,
  onSubmitSelection,
  onClose,
}: MultiMediaPickerProps) {
  const [selectedPresetKey, setSelectedPresetKey] = useState<string>("best");
  const [selectedIndexes, setSelectedIndexes] = useState<Set<number>>(
    () => new Set(items.map((item) => item.index)),
  );

  useEffect(() => {
    setSelectedIndexes(new Set(items.map((item) => item.index)));
  }, [media.id, items]);

  const platformMeta = PLATFORM_META_MAP.get(media.platform);
  const platformName = platformMeta?.name ?? media.platform;
  const platformColor = platformMeta?.color ?? "var(--accent)";

  const selectedItems = useMemo(
    () => items.filter((item) => selectedIndexes.has(item.index)),
    [items, selectedIndexes],
  );

  const selectedPreset =
    MULTI_MEDIA_PRESETS.find((option) => option.key === selectedPresetKey) ??
    MULTI_MEDIA_PRESETS[0];

  const allSelected =
    items.length > 0 && selectedItems.length === items.length;

  function toggleItem(index: number) {
    setSelectedIndexes((prev) => {
      const next = new Set(prev);
      if (next.has(index)) {
        next.delete(index);
      } else {
        next.add(index);
      }
      return next;
    });
  }

  function handleSelectAll() {
    setSelectedIndexes(new Set(items.map((item) => item.index)));
  }

  function handleClearSelection() {
    setSelectedIndexes(new Set());
  }

  function handleSubmit() {
    if (selectedItems.length === 0 || isSubmitting) return;
    const playlistItemsSpec = selectedItems
      .map((item) => item.index)
      .sort((a, b) => a - b)
      .join(",");

    onSubmitSelection({
      media,
      items: selectedItems,
      playlistItemsSpec,
      mode: selectedPreset.mode,
      preset: selectedPreset.preset,
      presetLabel: selectedPreset.label,
      extension: selectedPreset.extension,
    });
  }

  const kindChipLabel =
    media.platform === "threads"
      ? `Multi-Media Threads • ${items.length} Klip`
      : `Carousel • ${items.length} Klip`;

  return (
    <section
      className="card multi-media-picker-card"
      aria-label={`Pemilih klip multi-media ${media.title}`}
    >
      <div className="playlist-picker-header">
        <div className="playlist-picker-heading">
          <div className="playlist-picker-badges">
            <span className="detected-platform-badge">
              <span
                className="dot"
                style={{ backgroundColor: platformColor }}
                aria-hidden="true"
              />
              <span>{platformName}</span>
            </span>

            <span className="result-chip is-accent">
              <ListPlusIcon className="btn-icon-sm" />
              <span>{kindChipLabel}</span>
            </span>

            {isSimulatedPreview ? (
              <span className="result-chip is-warning-chip">
                Preview Browser
              </span>
            ) : null}
          </div>

          <h3 className="playlist-picker-title" title={media.title}>
            {media.title}
          </h3>

          <div className="playlist-picker-meta">
            {media.uploader ? (
              <span className="media-preview-author">
                <UserIcon className="media-preview-meta-icon" />
                <span>{media.uploader}</span>
              </span>
            ) : null}

            <span className="media-stat-chip">
              {items.length} klip publik terdeteksi
            </span>
          </div>
        </div>

        {onClose ? (
          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label="Tutup pemilih multi-media"
            title="Tutup"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        ) : null}
      </div>

      <div className="multi-media-toolbar">
        <span className="multi-media-toolbar-hint">
          Centang klip yang ingin diunduh (diproses via{" "}
          <code>--playlist-items</code> secara aman).
        </span>

        <div className="playlist-select-actions">
          <button
            type="button"
            className="secondary-btn inline-btn playlist-toolbar-btn"
            onClick={handleSelectAll}
            disabled={isSubmitting || allSelected}
          >
            <CheckCircleIcon className="btn-icon-sm" />
            <span>Pilih Semua</span>
          </button>

          <button
            type="button"
            className="secondary-btn inline-btn playlist-toolbar-btn"
            onClick={handleClearSelection}
            disabled={isSubmitting || selectedItems.length === 0}
          >
            <span>Batal Pilih</span>
          </button>
        </div>
      </div>

      <div
        className="multi-media-grid"
        role="list"
        aria-label="Daftar klip dalam postingan multi-media"
      >
        {items.map((item) => {
          const isChecked = selectedIndexes.has(item.index);
          const durationText = formatDuration(item.durationSeconds);

          return (
            <label
              key={`${item.index}-${item.id}`}
              role="listitem"
              className={`multi-media-item-card${isChecked ? " is-selected" : ""}`}
            >
              <MultiMediaThumb item={item} platformName={platformName} />

              <div className="multi-media-item-body">
                <div className="multi-media-item-top">
                  <input
                    type="checkbox"
                    className="playlist-entry-checkbox"
                    checked={isChecked}
                    disabled={isSubmitting}
                    onChange={() => toggleItem(item.index)}
                    aria-label={`Pilih item #${item.index}: ${item.title}`}
                  />
                  <span className="multi-media-item-title" title={item.title}>
                    {item.title}
                  </span>
                </div>

                <div className="multi-media-item-chips">
                  {item.resolution ? (
                    <span className="preset-ext-badge">{item.resolution}</span>
                  ) : null}
                  {item.extension ? (
                    <span className="preset-ext-badge">
                      {item.extension.toUpperCase()}
                    </span>
                  ) : null}
                  {durationText ? (
                    <span className="multi-media-meta-text">
                      {durationText}
                    </span>
                  ) : null}
                </div>
              </div>
            </label>
          );
        })}
      </div>

      <div className="playlist-picker-footer">
        <div className="playlist-preset-block">
          <span className="batch-preset-label">Kualitas unduhan item:</span>
          <div
            className="batch-preset-pills"
            role="radiogroup"
            aria-label="Pilih preset kualitas untuk item multi-media terpilih"
          >
            {MULTI_MEDIA_PRESETS.map((option) => {
              const isSelected = option.key === selectedPreset.key;
              return (
                <button
                  key={option.key}
                  type="button"
                  role="radio"
                  aria-checked={isSelected}
                  className={`batch-preset-pill${isSelected ? " is-selected" : ""}`}
                  onClick={() => setSelectedPresetKey(option.key)}
                  disabled={isSubmitting}
                >
                  {option.label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="playlist-submit-row">
          <span className="playlist-selection-summary">
            <strong>{selectedItems.length}</strong> dari {items.length} item
            dipilih ({selectedPreset.label} •{" "}
            {selectedPreset.extension.toUpperCase()})
          </span>

          <button
            type="button"
            className="primary-btn inline-btn playlist-submit-btn"
            onClick={handleSubmit}
            disabled={selectedItems.length === 0 || isSubmitting}
          >
            <DownloadIcon className="btn-icon-sm" />
            <span>
              {isSubmitting
                ? "Memasukkan ke Antrean..."
                : `Unduh ${selectedItems.length} Item Terpilih`}
            </span>
          </button>
        </div>
      </div>
    </section>
  );
}
