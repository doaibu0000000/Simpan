import { PLATFORM_LIST, type Platform } from "../types";

export interface MediaPreviewSkeletonProps {
  /** Platform terdeteksi (opsional) agar pesan status loading lebih kontekstual. */
  platform?: Platform | null;
}

export function MediaPreviewSkeleton({ platform }: MediaPreviewSkeletonProps) {
  const platformName = platform
    ? PLATFORM_LIST.find((item) => item.id === platform)?.name ?? platform
    : null;

  const statusText = platformName
    ? `Memeriksa metadata publik ${platformName}, daftar format, dan subtitle...`
    : "Memeriksa metadata publik, daftar format, dan subtitle...";

  return (
    <section
      className="card media-preview-card skeleton-card"
      role="status"
      aria-live="polite"
      aria-busy="true"
      aria-label={statusText}
    >
      <div className="skeleton-status-banner">
        <span className="skeleton-pulse-dot" aria-hidden="true" />
        <span>{statusText}</span>
      </div>

      <div className="media-preview-layout" aria-hidden="true">
        <div className="skeleton-box skeleton-thumb" />

        <div className="media-preview-body">
          <div className="skeleton-row">
            <span className="skeleton-box skeleton-pill-md" />
            <span className="skeleton-box skeleton-pill-sm" />
          </div>

          <div className="skeleton-title-group">
            <span className="skeleton-box skeleton-line-lg" />
            <span className="skeleton-box skeleton-line-md" />
          </div>

          <span className="skeleton-box skeleton-line-author" />

          <div className="skeleton-row">
            <span className="skeleton-box skeleton-chip" />
            <span className="skeleton-box skeleton-chip" />
            <span className="skeleton-box skeleton-chip-sm" />
          </div>

          <span className="skeleton-box skeleton-line-url" />
        </div>
      </div>

      <div className="media-preview-slot" aria-hidden="true">
        <div className="format-selector-header">
          <div className="skeleton-title-group skeleton-selector-heading">
            <span className="skeleton-box skeleton-line-heading" />
            <span className="skeleton-box skeleton-line-sub" />
          </div>
          <span className="skeleton-box skeleton-mode-switch" />
        </div>

        <div className="preset-grid">
          <div className="skeleton-preset-card">
            <span className="skeleton-box skeleton-line-preset-title" />
            <span className="skeleton-box skeleton-line-preset-desc" />
            <span className="skeleton-box skeleton-line-preset-meta" />
          </div>
          <div className="skeleton-preset-card">
            <span className="skeleton-box skeleton-line-preset-title" />
            <span className="skeleton-box skeleton-line-preset-desc" />
            <span className="skeleton-box skeleton-line-preset-meta" />
          </div>
          <div className="skeleton-preset-card">
            <span className="skeleton-box skeleton-line-preset-title" />
            <span className="skeleton-box skeleton-line-preset-desc" />
            <span className="skeleton-box skeleton-line-preset-meta" />
          </div>
        </div>

        <div className="format-selector-footer">
          <div className="skeleton-title-group skeleton-summary-block">
            <span className="skeleton-box skeleton-line-kicker" />
            <span className="skeleton-box skeleton-line-summary" />
          </div>
          <span className="skeleton-box skeleton-action-btn" />
        </div>
      </div>
    </section>
  );
}
