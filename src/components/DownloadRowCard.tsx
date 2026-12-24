import { useEffect, useState } from "react";
import {
  formatBytes,
  formatEta,
  formatPercent,
  formatPresetLabel,
  formatSpeed,
} from "../lib/formatters";
import {
  PLATFORM_LIST,
  type DownloadTask,
  type Platform,
  type PlatformMeta,
} from "../types";
import {
  CloseIcon,
  FilmIcon,
  FolderSolidIcon,
  MusicIcon,
  PlayIcon,
  RefreshIcon,
} from "./Icons";

const PLATFORM_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

export interface DownloadRowCardProps {
  task: DownloadTask;
  postprocessor?: string | null;
  isActionPending?: boolean;
  onCancel: (taskId: string) => void;
  onRetry: (taskId: string) => void;
  onOpenFile: (task: DownloadTask) => void;
  onRevealInFolder: (task: DownloadTask) => void;
  onRemove: (taskId: string) => void;
}

function isAudioPreset(task: DownloadTask): boolean {
  return (
    task.request.preset.type === "audio_mp3" ||
    task.request.preset.type === "audio_m4a"
  );
}

export function DownloadRowCard({
  task,
  postprocessor = null,
  isActionPending = false,
  onCancel,
  onRetry,
  onOpenFile,
  onRevealInFolder,
  onRemove,
}: DownloadRowCardProps) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [task.thumbnailUrl]);

  const platform = PLATFORM_MAP.get(task.request.platform);
  const audioMode = isAudioPreset(task);
  const title = task.title?.trim() || task.request.url;
  const presetLabel = formatPresetLabel(task.request.preset);

  const isCompleted = task.status === "completed";
  const isFailed = task.status === "failed";
  const isCancelled = task.status === "cancelled";
  const isTerminal = isCompleted || isFailed || isCancelled;
  const isIndeterminate =
    task.status === "queued" ||
    task.status === "inspecting" ||
    task.status === "muxing";

  const percent = isCompleted
    ? 100
    : Math.min(100, Math.max(0, task.progress?.percent ?? 0));
  const speedText = formatSpeed(task.progress?.speedBytesPerSec);
  const etaText = formatEta(task.progress?.etaSeconds);
  const downloadedText = formatBytes(task.progress?.downloadedBytes);
  const totalText = formatBytes(task.progress?.totalBytes);

  return (
    <article className="dl-row-card" aria-label={title}>
      <div className="dl-thumb" aria-hidden="true">
        {task.thumbnailUrl && !imgFailed ? (
          <img
            src={task.thumbnailUrl}
            alt=""
            loading="lazy"
            referrerPolicy="no-referrer"
            onError={() => setImgFailed(true)}
          />
        ) : audioMode ? (
          <MusicIcon className="dl-thumb-fallback-icon" />
        ) : (
          <FilmIcon className="dl-thumb-fallback-icon" />
        )}
      </div>

      <div className="dl-body">
        <div className="dl-title-row">
          {platform ? (
            <span
              className="platform-dot"
              style={{ backgroundColor: platform.color }}
              title={platform.name}
              aria-hidden="true"
            />
          ) : null}
          <span className="dl-title" title={title}>
            {title}
          </span>
        </div>

        <div className="dl-meta-row">
          <span className="dl-format-tag">{presetLabel}</span>

          {isCompleted ? (
            <>
              <span className="dl-status-ok">Download finished</span>
              {totalText || downloadedText ? (
                <span>&middot; {totalText ?? downloadedText}</span>
              ) : null}
            </>
          ) : isFailed ? (
            <span
              className="dl-status-err"
              title={task.errorMessage ?? "Download failed"}
            >
              {task.errorMessage ?? "Download failed"}
            </span>
          ) : isCancelled ? (
            <span>Cancelled</span>
          ) : task.status === "queued" ? (
            <span>Queued&hellip;</span>
          ) : task.status === "inspecting" ? (
            <span>Preparing&hellip;</span>
          ) : task.status === "muxing" ? (
            <span>
              {postprocessor ? `Processing (${postprocessor})` : "Processing FFmpeg"}&hellip;
            </span>
          ) : (
            <>
              <span>{formatPercent(percent)}</span>
              {speedText ? <span>&middot; {speedText}</span> : null}
              {etaText ? <span>&middot; ETA {etaText}</span> : null}
              {totalText ? (
                <span>
                  &middot; {downloadedText ?? "0 B"} / {totalText}
                </span>
              ) : null}
            </>
          )}
        </div>

        <div className="dl-progress-track" aria-hidden="true">
          <div
            className={`dl-progress-fill${
              isCompleted
                ? " is-completed"
                : isFailed
                  ? " is-failed"
                  : isIndeterminate
                    ? " is-indeterminate"
                    : ""
            }`}
            style={{ width: isIndeterminate ? undefined : `${percent}%` }}
          />
        </div>
      </div>

      <div className="dl-actions">
        {isCompleted ? (
          <>
            {task.outputPath ? (
              <button
                type="button"
                className="dl-action-btn"
                title="Open file"
                aria-label="Open file"
                disabled={isActionPending}
                onClick={() => onOpenFile(task)}
              >
                <PlayIcon className="dl-action-svg" />
              </button>
            ) : null}
            <button
              type="button"
              className="dl-action-btn"
              title="Show in folder"
              aria-label="Show in folder"
              disabled={isActionPending}
              onClick={() => onRevealInFolder(task)}
            >
              <FolderSolidIcon className="dl-action-svg" />
            </button>
            <button
              type="button"
              className="dl-action-btn is-danger"
              title="Remove from list"
              aria-label="Remove from list"
              disabled={isActionPending}
              onClick={() => onRemove(task.id)}
            >
              <CloseIcon className="dl-action-svg" />
            </button>
          </>
        ) : isTerminal ? (
          <>
            <button
              type="button"
              className="dl-action-btn"
              title="Retry download"
              aria-label="Retry download"
              disabled={isActionPending}
              onClick={() => onRetry(task.id)}
            >
              <RefreshIcon className="dl-action-svg" />
            </button>
            <button
              type="button"
              className="dl-action-btn is-danger"
              title="Remove from list"
              aria-label="Remove from list"
              disabled={isActionPending}
              onClick={() => onRemove(task.id)}
            >
              <CloseIcon className="dl-action-svg" />
            </button>
          </>
        ) : (
          <button
            type="button"
            className="dl-action-btn is-danger"
            title="Cancel download"
            aria-label="Cancel download"
            disabled={isActionPending}
            onClick={() => onCancel(task.id)}
          >
            <CloseIcon className="dl-action-svg" />
          </button>
        )}
      </div>
    </article>
  );
}
