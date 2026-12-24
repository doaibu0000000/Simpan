import { useEffect, useState } from "react";
import { formatBytes, formatRelativeTimestamp } from "../lib/formatters";
import {
  PLATFORM_LIST,
  type HistoryEntry,
  type Platform,
  type PlatformMeta,
} from "../types";
import {
  CloseIcon,
  FolderSolidIcon,
  SearchIcon,
  TrashIcon,
} from "./Icons";

const PLATFORM_MAP = new Map<Platform, PlatformMeta>(
  PLATFORM_LIST.map((item) => [item.id, item]),
);

export interface HistoryPopoverProps {
  open: boolean;
  entries: HistoryEntry[];
  isLoading?: boolean;
  onClose: () => void;
  onSelectUrl: (url: string) => void;
  onRevealEntry: (entry: HistoryEntry) => void;
  onDeleteEntry: (entryId: string) => void;
  onClearAll: () => void;
}

export function HistoryPopover({
  open,
  entries,
  isLoading = false,
  onClose,
  onSelectUrl,
  onRevealEntry,
  onDeleteEntry,
  onClearAll,
}: HistoryPopoverProps) {
  const [query, setQuery] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);

  useEffect(() => {
    if (!open) {
      setQuery("");
      setConfirmClear(false);
      return;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const needle = query.trim().toLowerCase();
  const filtered = needle
    ? entries.filter(
        (item) =>
          item.title.toLowerCase().includes(needle) ||
          item.url.toLowerCase().includes(needle) ||
          item.platform.toLowerCase().includes(needle),
      )
    : entries;

  return (
    <>
      <div className="popover-backdrop" onClick={onClose} aria-hidden="true" />
      <section
        className="history-popover"
        role="dialog"
        aria-label="Download history"
      >
        <div className="popover-header">
          <h3 className="popover-title">History</h3>
          <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
            {entries.length > 0 ? (
              confirmClear ? (
                <>
                  <button
                    type="button"
                    className="btn-ghost-sm is-danger"
                    onClick={() => {
                      setConfirmClear(false);
                      onClearAll();
                    }}
                  >
                    Confirm clear
                  </button>
                  <button
                    type="button"
                    className="btn-ghost-sm"
                    onClick={() => setConfirmClear(false)}
                  >
                    Cancel
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="btn-ghost-sm"
                  onClick={() => setConfirmClear(true)}
                >
                  Clear all
                </button>
              )
            ) : null}
            <button
              type="button"
              className="icon-btn"
              onClick={onClose}
              aria-label="Close history"
            >
              <CloseIcon className="btn-icon-sm" />
            </button>
          </div>
        </div>

        {entries.length > 0 ? (
          <div className="popover-search-row">
            <SearchIcon className="popover-search-icon" />
            <input
              type="search"
              className="popover-search-input"
              placeholder="Search links or titles..."
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              autoFocus
            />
          </div>
        ) : null}

        <div className="popover-body">
          {isLoading ? (
            <div className="popover-empty">Loading history&hellip;</div>
          ) : filtered.length === 0 ? (
            <div className="popover-empty">
              {entries.length === 0
                ? "History is empty"
                : "No matching downloads found"}
            </div>
          ) : (
            filtered.map((entry) => {
              const meta = PLATFORM_MAP.get(entry.platform);
              const size = formatBytes(entry.filesizeBytes);
              return (
                <div key={entry.id} className="history-item-row">
                  <button
                    type="button"
                    className="history-item-main"
                    onClick={() => {
                      onSelectUrl(entry.url);
                      onClose();
                    }}
                    title={`Paste & inspect: ${entry.url}`}
                  >
                    <span className="history-item-title">{entry.title}</span>
                    <span className="history-item-meta">
                      {meta ? (
                        <span
                          className="platform-dot"
                          style={{ backgroundColor: meta.color }}
                        />
                      ) : null}
                      <span>{meta?.name ?? entry.platform}</span>
                      {size ? <span>&middot; {size}</span> : null}
                      <span>
                        &middot; {formatRelativeTimestamp(entry.downloadedAtEpochMs)}
                      </span>
                    </span>
                  </button>

                  <div className="history-item-actions">
                    <button
                      type="button"
                      className="dl-action-btn"
                      title="Show in folder"
                      aria-label="Show in folder"
                      onClick={() => onRevealEntry(entry)}
                    >
                      <FolderSolidIcon className="dl-action-svg" />
                    </button>
                    <button
                      type="button"
                      className="dl-action-btn is-danger"
                      title="Remove from history"
                      aria-label="Remove from history"
                      onClick={() => onDeleteEntry(entry.id)}
                    >
                      <TrashIcon className="dl-action-svg" />
                    </button>
                  </div>
                </div>
              );
            })
          )}
        </div>
      </section>
    </>
  );
}
