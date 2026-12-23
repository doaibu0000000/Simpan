import { type ReactNode, useEffect, useState } from "react";
import {
  formatBytes,
  formatDuration,
  formatMediaKindLabel,
} from "../lib/formatters";
import {
  PLATFORM_LIST,
  type MediaInfo,
  type Platform,
  type PlatformMeta,
  type QualityPresetOption,
} from "../types";
import { ExternalLinkIcon, FilmIcon, UserIcon } from "./Icons";

const PLATFORM_META_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

function isSafeHttpUrl(value: string): boolean {
  try {
    const parsed = new URL(value);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export interface MediaPreviewCardProps {
  media: MediaInfo;
  /** Daftar preset kualitas hasil inspeksi (digunakan untuk ringkasan estimasi ukuran & PR #17). */
  presets?: readonly QualityPresetOption[];
  /** Menandai preview simulasi pada mode browser Vite (di luar runtime Tauri). */
  isSimulatedPreview?: boolean;
  /** Slot aksi tambahan di bagian bawah card (disiapkan untuk Quality & Format Selector PR #17). */
  actionsSlot?: ReactNode;
  /** Konten anak opsional di bagian bawah card (alternatif slot untuk PR #17). */
  children?: ReactNode;
}

export function MediaPreviewCard({
  media,
  presets = [],
  isSimulatedPreview = false,
  actionsSlot,
  children,
}: MediaPreviewCardProps) {
  const [thumbnailFailed, setThumbnailFailed] = useState(false);

  useEffect(() => {
    setThumbnailFailed(false);
  }, [media.id, media.thumbnailUrl]);

  const platformMeta = PLATFORM_META_MAP.get(media.platform);
  const platformName = platformMeta?.name ?? media.platform;
  const platformColor = platformMeta?.color ?? "var(--accent)";

  const formattedDuration = formatDuration(media.durationSeconds);
  const mediaKindLabel = formatMediaKindLabel(media.kind);
  const showThumbnailImage = Boolean(
    media.thumbnailUrl && isSafeHttpUrl(media.thumbnailUrl) && !thumbnailFailed,
  );
  const hasSafeSourceUrl = isSafeHttpUrl(media.url);

  const bestEstimatedBytes =
    presets.find((preset) => !preset.isAudioOnly && preset.estimatedFilesizeBytes != null)
      ?.estimatedFilesizeBytes ??
    media.formats.find((format) => format.filesizeBytes != null)?.filesizeBytes ??
    null;
  const formattedEstimatedSize = formatBytes(bestEstimatedBytes);

  const hasBottomSlot = Boolean(actionsSlot || children);

  return (
    <article className="card media-preview-card" aria-label={`Pratinjau media ${media.title}`}>
      <div className="media-preview-layout">
        <div className="media-preview-thumb">
          {showThumbnailImage ? (
            <img
              src={media.thumbnailUrl ?? undefined}
              alt={`Thumbnail ${media.title}`}
              className="media-preview-img"
              loading="lazy"
              referrerPolicy="no-referrer"
              onError={() => setThumbnailFailed(true)}
            />
          ) : (
            <div className="media-preview-fallback" aria-label="Thumbnail tidak tersedia">
              <FilmIcon className="media-preview-fallback-icon" />
              <span className="media-preview-fallback-title">{platformName}</span>
              <span className="media-preview-fallback-sub">Pratinjau Media</span>
            </div>
          )}

          <span className="media-kind-overlay">{mediaKindLabel}</span>

          {formattedDuration ? (
            <span className="media-duration-badge" aria-label={`Durasi ${formattedDuration}`}>
              {formattedDuration}
            </span>
          ) : null}
        </div>

        <div className="media-preview-body">
          <div className="media-preview-badges">
            <span className="detected-platform-badge">
              <span
                className="dot"
                style={{ backgroundColor: platformColor }}
                aria-hidden="true"
              />
              <span>{platformName}</span>
            </span>

            {isSimulatedPreview ? (
              <span className="result-chip is-warning-chip">Preview Browser</span>
            ) : null}
          </div>

          <h3 className="media-preview-title" title={media.title}>
            {media.title}
          </h3>

          <div className="media-preview-author">
            <UserIcon className="media-preview-meta-icon" />
            <span>{media.uploader ?? "Kreator Publik"}</span>
          </div>

          <div className="media-preview-stats">
            <span className="media-stat-chip">
              {media.formats.length} format tersedia
            </span>
            <span className="media-stat-chip">
              {media.subtitles.length > 0
                ? `${media.subtitles.length} subtitle`
                : "Tanpa subtitle"}
            </span>
            {formattedEstimatedSize ? (
              <span className="media-stat-chip">Est. {formattedEstimatedSize}</span>
            ) : null}
          </div>

          {hasSafeSourceUrl ? (
            <a
              href={media.url}
              target="_blank"
              rel="noopener noreferrer"
              className="media-source-link"
              title={media.url}
            >
              <ExternalLinkIcon className="media-preview-meta-icon" />
              <span className="media-source-link-text">{media.url}</span>
            </a>
          ) : null}
        </div>
      </div>

      {hasBottomSlot ? (
        <div className="media-preview-slot" data-slot="format-selector">
          {actionsSlot}
          {children}
        </div>
      ) : null}
    </article>
  );
}
