import type { ClipboardPermissionState, ClipboardSuggestion } from "../hooks";
import { PLATFORM_LIST, type Platform, type PlatformMeta } from "../types";
import {
  AlertTriangleIcon,
  ClipboardIcon,
  CloseIcon,
  DownloadIcon,
  RefreshIcon,
} from "./Icons";

const PLATFORM_META_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

export interface ClipboardSuggestionBannerProps {
  enabled: boolean;
  suggestion: ClipboardSuggestion | null;
  permissionState: ClipboardPermissionState;
  isChecking?: boolean;
  permissionNoticeDismissed?: boolean;
  onUseSuggestion: () => void;
  onDismissSuggestion: () => void;
  onRetryPermission: () => void;
  onDismissPermissionNotice: () => void;
  onDisableWatcher: () => void;
}

export function ClipboardSuggestionBanner({
  enabled,
  suggestion,
  permissionState,
  isChecking = false,
  permissionNoticeDismissed = false,
  onUseSuggestion,
  onDismissSuggestion,
  onRetryPermission,
  onDismissPermissionNotice,
  onDisableWatcher,
}: ClipboardSuggestionBannerProps) {
  if (!enabled) {
    return null;
  }

  if (suggestion) {
    const { parsed } = suggestion;
    const platformMeta = PLATFORM_META_MAP.get(parsed.platform);
    const platformName = platformMeta?.name ?? parsed.platform;
    const platformColor = platformMeta?.color ?? "var(--accent)";
    const showPlaylistChip = parsed.hasPlaylist || parsed.kindHint === "playlist";
    const showCarouselChip = parsed.kindHint === "carousel";
    const showShortLinkChip = parsed.isShortLink;

    return (
      <section
        className="clipboard-banner is-suggestion"
        role="region"
        aria-label="Tautan publik terdeteksi di clipboard"
        aria-live="polite"
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.preventDefault();
            onDismissSuggestion();
          }
        }}
      >
        <div className="clipboard-banner-main">
          <span className="clipboard-banner-icon" aria-hidden="true">
            <ClipboardIcon />
          </span>

          <div className="clipboard-banner-copy">
            <div className="clipboard-banner-title-row">
              <strong>Tautan publik terdeteksi di clipboard</strong>
              <span className="clipboard-platform-pill">
                <span
                  className="dot"
                  style={{ backgroundColor: platformColor }}
                  aria-hidden="true"
                />
                <span>{platformName}</span>
              </span>
              {showPlaylistChip ? (
                <span className="clipboard-context-chip">Playlist</span>
              ) : null}
              {showCarouselChip ? (
                <span className="clipboard-context-chip">Carousel</span>
              ) : null}
              {showShortLinkChip ? (
                <span className="clipboard-context-chip is-muted">
                  Short Link
                </span>
              ) : null}
            </div>

            <code
              className="clipboard-banner-url"
              title={parsed.normalizedUrl}
            >
              {parsed.normalizedUrl}
            </code>
          </div>
        </div>

        <div className="clipboard-banner-actions">
          <button
            type="button"
            className="primary-btn inline-btn clipboard-banner-btn"
            onClick={onUseSuggestion}
          >
            <DownloadIcon className="btn-icon-sm" />
            <span>Isi ke Download</span>
          </button>

          <button
            type="button"
            className="secondary-btn inline-btn clipboard-banner-btn"
            onClick={onDismissSuggestion}
          >
            Abaikan
          </button>

          <button
            type="button"
            className="clipboard-banner-mute-btn"
            onClick={onDisableWatcher}
            title="Matikan detektor tautan clipboard"
          >
            Matikan
          </button>

          <button
            type="button"
            className="icon-btn clipboard-banner-close"
            onClick={onDismissSuggestion}
            aria-label="Tutup saran tautan clipboard"
            title="Tutup"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>
      </section>
    );
  }

  if (
    !permissionNoticeDismissed &&
    (permissionState === "denied" || permissionState === "unsupported")
  ) {
    return (
      <section
        className="clipboard-banner is-warning"
        role="status"
        aria-label="Status izin clipboard"
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.preventDefault();
            onDismissPermissionNotice();
          }
        }}
      >
        <div className="clipboard-banner-main">
          <span className="clipboard-banner-icon is-warn" aria-hidden="true">
            <AlertTriangleIcon />
          </span>

          <div className="clipboard-banner-copy">
            <strong>
              {permissionState === "unsupported"
                ? "Pembacaan clipboard otomatis tidak tersedia di browser ini"
                : "Izin baca clipboard belum diberikan"}
            </strong>
            <p className="clipboard-banner-desc">
              {permissionState === "unsupported"
                ? "Anda tetap dapat menempel tautan manual memakai tombol Tempel atau Ctrl+V."
                : "Berikan izin baca clipboard untuk mengaktifkan auto-fill tautan, atau matikan detektor kapan saja."}
            </p>
          </div>
        </div>

        <div className="clipboard-banner-actions">
          {permissionState === "denied" ? (
            <button
              type="button"
              className="secondary-btn inline-btn clipboard-banner-btn"
              onClick={onRetryPermission}
              disabled={isChecking}
            >
              <RefreshIcon className="btn-icon-sm" />
              <span>{isChecking ? "Memeriksa..." : "Coba Lagi"}</span>
            </button>
          ) : null}

          <button
            type="button"
            className="secondary-btn inline-btn clipboard-banner-btn"
            onClick={onDisableWatcher}
          >
            Matikan Detektor
          </button>

          <button
            type="button"
            className="icon-btn clipboard-banner-close"
            onClick={onDismissPermissionNotice}
            aria-label="Tutup peringatan izin clipboard"
            title="Tutup"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>
      </section>
    );
  }

  return null;
}
