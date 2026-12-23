import {
  formatBytes,
  formatEta,
  formatPercent,
  formatSpeed,
} from "../lib/formatters";
import {
  PLATFORM_LIST,
  type DownloadProgress,
  type DownloadStatus,
  type Platform,
  type PlatformMeta,
} from "../types";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  ClockIcon,
  CloseIcon,
  ExternalLinkIcon,
  FolderIcon,
  GaugeIcon,
  RefreshIcon,
} from "./Icons";

const PLATFORM_META_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

export interface ActiveDownloadItem {
  taskId: string;
  title: string;
  platform: Platform;
  presetLabel: string;
  extension: string;
  outputDir: string;
  outputPath: string | null;
  status: DownloadStatus;
  progress: DownloadProgress | null;
  postprocessor: string | null;
  errorMessage: string | null;
  isSimulatedPreview?: boolean;
}

export interface ActiveDownloadCardProps {
  item: ActiveDownloadItem;
  isActionPending?: boolean;
  onCancel?: (taskId: string) => void;
  onRetry?: (taskId: string) => void;
  onOpenFile?: (item: ActiveDownloadItem) => void;
  onRevealInFolder?: (item: ActiveDownloadItem) => void;
  onDismiss?: (taskId: string) => void;
}

interface StatusPresentation {
  label: string;
  toneClass: string;
  isAnimated: boolean;
}

function getStatusPresentation(status: DownloadStatus): StatusPresentation {
  switch (status) {
    case "queued":
      return {
        label: "Menunggu",
        toneClass: "is-queued",
        isAnimated: false,
      };
    case "inspecting":
      return {
        label: "Memeriksa",
        toneClass: "is-downloading",
        isAnimated: true,
      };
    case "downloading":
      return {
        label: "Mengunduh",
        toneClass: "is-downloading",
        isAnimated: true,
      };
    case "muxing":
      return {
        label: "Muxing FFmpeg",
        toneClass: "is-muxing",
        isAnimated: true,
      };
    case "completed":
      return {
        label: "Selesai",
        toneClass: "is-completed",
        isAnimated: false,
      };
    case "failed":
      return {
        label: "Gagal",
        toneClass: "is-failed",
        isAnimated: false,
      };
    case "cancelled":
      return {
        label: "Dibatalkan",
        toneClass: "is-cancelled",
        isAnimated: false,
      };
  }
}

function isTerminalStatus(status: DownloadStatus): boolean {
  return status === "completed" || status === "failed" || status === "cancelled";
}

function isCancellableStatus(status: DownloadStatus): boolean {
  return (
    status === "queued" ||
    status === "inspecting" ||
    status === "downloading" ||
    status === "muxing"
  );
}

function isRetryableStatus(status: DownloadStatus): boolean {
  return status === "failed" || status === "cancelled";
}

function formatTransferredText(
  progress: DownloadProgress | null,
  status: DownloadStatus,
): string {
  const downloaded = formatBytes(progress?.downloadedBytes);
  const total = formatBytes(progress?.totalBytes);

  if (downloaded && total) {
    return `${downloaded} / ${total}`;
  }
  if (downloaded && (progress?.downloadedBytes ?? 0) > 0) {
    return downloaded;
  }
  if (total) {
    return status === "completed" ? `${total} / ${total}` : `0 B / ${total}`;
  }
  if (status === "queued" || status === "inspecting" || status === "downloading") {
    return "Menghitung ukuran...";
  }
  if (status === "muxing") {
    return "Menyatukan media...";
  }
  return "—";
}

function formatSpeedText(
  progress: DownloadProgress | null,
  status: DownloadStatus,
  postprocessor: string | null,
): string {
  if (status === "muxing") {
    return postprocessor ? `FFmpeg (${postprocessor})` : "Memproses lokal";
  }
  if (status === "completed") {
    return "Selesai";
  }
  if (status === "failed" || status === "cancelled") {
    return "—";
  }

  const speed = formatSpeed(progress?.speedBytesPerSec);
  if (speed) {
    return speed;
  }
  return status === "queued" ? "Antre" : "Menghitung...";
}

function formatEtaText(
  progress: DownloadProgress | null,
  status: DownloadStatus,
): string {
  if (status === "completed") {
    return "00:00";
  }
  if (status === "muxing") {
    return "Hampir selesai";
  }
  if (status === "failed" || status === "cancelled") {
    return "—";
  }

  const eta = formatEta(progress?.etaSeconds);
  if (eta) {
    return eta;
  }
  return status === "queued" ? "Menunggu" : "Menghitung...";
}

export function ActiveDownloadCard({
  item,
  isActionPending = false,
  onCancel,
  onRetry,
  onOpenFile,
  onRevealInFolder,
  onDismiss,
}: ActiveDownloadCardProps) {
  const platformMeta = PLATFORM_META_MAP.get(item.platform);
  const platformName = platformMeta?.name ?? item.platform;
  const platformColor = platformMeta?.color ?? "var(--accent)";
  const statusInfo = getStatusPresentation(item.status);

  const rawPercent =
    item.status === "completed"
      ? 100
      : (item.progress?.percent ?? (item.status === "muxing" ? 100 : 0));
  const clampedPercent = Math.min(
    100,
    Math.max(0, Number.isFinite(rawPercent) ? rawPercent : 0),
  );
  const roundedPercent = Math.round(clampedPercent);
  const percentText = formatPercent(clampedPercent);

  const speedText = formatSpeedText(
    item.progress,
    item.status,
    item.postprocessor,
  );
  const transferredText = formatTransferredText(item.progress, item.status);
  const etaText = formatEtaText(item.progress, item.status);

  const destinationLabel =
    item.status === "completed" && item.outputPath
      ? "File hasil"
      : "Folder tujuan";
  const destinationValue =
    item.status === "completed" && item.outputPath
      ? item.outputPath
      : item.outputDir;

  const canCancel = Boolean(onCancel && isCancellableStatus(item.status));
  const canRetry = Boolean(onRetry && isRetryableStatus(item.status));
  const canOpenFile = Boolean(
    onOpenFile && item.status === "completed" && item.outputPath,
  );
  const canRevealInFolder = Boolean(
    onRevealInFolder &&
      item.status === "completed" &&
      (item.outputPath || item.outputDir),
  );
  const canDismiss = Boolean(onDismiss && isTerminalStatus(item.status));
  const hasActionFooter =
    canCancel || canRetry || canOpenFile || canRevealInFolder;

  return (
    <article
      className={`card active-dl-card ${statusInfo.toneClass}`}
      aria-label={`Unduhan ${item.title} (${statusInfo.label})`}
    >
      <div className="active-dl-top">
        <div className="active-dl-badges">
          <span className="detected-platform-badge">
            <span
              className="dot"
              style={{ backgroundColor: platformColor }}
              aria-hidden="true"
            />
            <span>{platformName}</span>
          </span>

          <span className="active-dl-format-chip">
            {item.presetLabel} • {item.extension.toUpperCase()}
          </span>

          {item.isSimulatedPreview ? (
            <span className="result-chip is-warning-chip">Preview Browser</span>
          ) : null}
        </div>

        <div className="active-dl-top-right">
          <span
            className={`active-dl-status-pill ${statusInfo.toneClass}`}
            role="status"
          >
            {item.status === "completed" ? (
              <CheckCircleIcon className="btn-icon-sm" />
            ) : item.status === "failed" ? (
              <AlertTriangleIcon className="btn-icon-sm" />
            ) : (
              <span
                className={`active-dl-status-dot${statusInfo.isAnimated ? " is-animated" : ""}`}
                aria-hidden="true"
              />
            )}
            <span>{statusInfo.label}</span>
          </span>

          {canDismiss ? (
            <button
              type="button"
              className="icon-btn active-dl-dismiss-btn"
              onClick={() => onDismiss?.(item.taskId)}
              disabled={isActionPending}
              aria-label={`Hapus kartu unduhan ${item.title}`}
              title="Hapus kartu"
            >
              <CloseIcon className="btn-icon-sm" />
            </button>
          ) : null}
        </div>
      </div>

      <div className="active-dl-heading">
        <h3 className="active-dl-title" title={item.title}>
          {item.title}
        </h3>

        <div className="active-dl-path" title={destinationValue}>
          <FolderIcon className="active-dl-path-icon" />
          <span className="active-dl-path-label">{destinationLabel}:</span>
          <span className="active-dl-path-value">{destinationValue}</span>
        </div>
      </div>

      <div className="active-dl-progress-block">
        <div className="active-dl-progress-header">
          <span className="active-dl-progress-caption">
            {item.status === "muxing"
              ? item.postprocessor
                ? `Menyatukan & memproses audio/video (${item.postprocessor})...`
                : "Menyatukan & memproses media melalui FFmpeg..."
              : item.status === "completed"
                ? "Unduhan selesai dan siap diputar."
                : item.status === "queued"
                  ? "Menyiapkan proses yt-dlp..."
                  : item.status === "failed"
                    ? "Unduhan terhenti sebelum selesai."
                    : item.status === "cancelled"
                      ? canRetry
                        ? "Unduhan dibatalkan. Klik Coba Lagi bila ingin mengulang."
                        : "Unduhan dibatalkan."
                      : "Mengunduh aliran media publik..."}
          </span>
          <strong className="active-dl-percent">{percentText}</strong>
        </div>

        <div
          className="active-dl-progress-track"
          role="progressbar"
          aria-label={`Progres unduhan ${item.title}`}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={roundedPercent}
          aria-valuetext={`${percentText} — ${statusInfo.label}`}
        >
          <div
            className={`active-dl-progress-fill ${statusInfo.toneClass}${statusInfo.isAnimated ? " is-animated" : ""}`}
            style={{ width: `${clampedPercent}%` }}
          />
        </div>
      </div>

      <dl className="active-dl-metrics">
        <div className="active-dl-metric">
          <dt className="active-dl-metric-label">
            <GaugeIcon className="active-dl-metric-icon" />
            <span>Kecepatan</span>
          </dt>
          <dd className="active-dl-metric-value">{speedText}</dd>
        </div>

        <div className="active-dl-metric">
          <dt className="active-dl-metric-label">
            <span>Terunduh / Total</span>
          </dt>
          <dd className="active-dl-metric-value">{transferredText}</dd>
        </div>

        <div className="active-dl-metric">
          <dt className="active-dl-metric-label">
            <ClockIcon className="active-dl-metric-icon" />
            <span>Sisa Waktu (ETA)</span>
          </dt>
          <dd className="active-dl-metric-value">{etaText}</dd>
        </div>
      </dl>

      {item.status === "failed" ? (
        <div className="active-dl-error-box" role="alert">
          <AlertTriangleIcon className="active-dl-error-icon" />
          <div className="active-dl-error-copy">
            <strong>Unduhan tidak dapat diselesaikan</strong>
            <p>
              {item.errorMessage ??
                "Terjadi kendala saat mengunduh media. Pastikan tautan bersifat publik non-DRM, folder tujuan dapat ditulisi, dan yt-dlp/FFmpeg terpasang."}
            </p>
          </div>
        </div>
      ) : null}

      {hasActionFooter ? (
        <div className="active-dl-actions">
          {canCancel ? (
            <button
              type="button"
              className="secondary-btn inline-btn active-dl-action-btn is-cancel"
              onClick={() => onCancel?.(item.taskId)}
              disabled={isActionPending}
              aria-label={`Batalkan unduhan ${item.title}`}
            >
              <CloseIcon className="btn-icon-sm" />
              <span>{isActionPending ? "Membatalkan..." : "Batalkan"}</span>
            </button>
          ) : null}

          {canRetry ? (
            <button
              type="button"
              className="primary-btn inline-btn active-dl-action-btn is-retry"
              onClick={() => onRetry?.(item.taskId)}
              disabled={isActionPending}
              aria-label={`Coba lagi unduhan ${item.title}`}
            >
              <RefreshIcon
                className={`btn-icon-sm${isActionPending ? " is-spinning" : ""}`}
              />
              <span>{isActionPending ? "Mengulang..." : "Coba Lagi"}</span>
            </button>
          ) : null}

          {canOpenFile ? (
            <button
              type="button"
              className="primary-btn inline-btn active-dl-action-btn is-open"
              onClick={() => onOpenFile?.(item)}
              disabled={isActionPending}
              aria-label={`Buka file hasil ${item.title}`}
            >
              <ExternalLinkIcon className="btn-icon-sm" />
              <span>Buka File</span>
            </button>
          ) : null}

          {canRevealInFolder ? (
            <button
              type="button"
              className="secondary-btn inline-btn active-dl-action-btn is-reveal"
              onClick={() => onRevealInFolder?.(item)}
              disabled={isActionPending}
              aria-label={`Tampilkan ${item.title} di folder`}
            >
              <FolderIcon className="btn-icon-sm" />
              <span>Tampilkan di Folder</span>
            </button>
          ) : null}
        </div>
      ) : null}
    </article>
  );
}
