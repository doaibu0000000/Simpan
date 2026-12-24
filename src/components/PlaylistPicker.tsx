import { useEffect, useMemo, useState } from "react";
import { formatDuration } from "../lib/formatters";
import {
  PLATFORM_LIST,
  type DownloadQualityPreset,
  type PlaylistEntry,
  type PlaylistInfo,
} from "../types";
import {
  CheckCircleIcon,
  CloseIcon,
  DownloadIcon,
  FilmIcon,
  ListPlusIcon,
  SearchIcon,
  UserIcon,
} from "./Icons";

interface PlaylistPresetOption {
  key: string;
  label: string;
  mode: "video" | "audio";
  preset: DownloadQualityPreset;
  extension: string;
}

const PLAYLIST_PRESETS: readonly PlaylistPresetOption[] = [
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

const YOUTUBE_COLOR =
  PLATFORM_LIST.find((item) => item.id === "youtube")?.color ?? "#ff0033";

function isSafeHttpUrl(value: string | null | undefined): boolean {
  if (!value) return false;
  try {
    const parsed = new URL(value);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export interface PlaylistDownloadSubmission {
  playlistTitle: string;
  entries: PlaylistEntry[];
  mode: "video" | "audio";
  preset: DownloadQualityPreset;
  presetLabel: string;
  extension: string;
}

export interface PlaylistPickerProps {
  playlist: PlaylistInfo;
  isSimulatedPreview?: boolean;
  isSubmitting?: boolean;
  onSubmitSelection: (submission: PlaylistDownloadSubmission) => void;
  onClose?: () => void;
}

function PlaylistEntryThumb({
  entry,
}: {
  entry: PlaylistEntry;
}) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [entry.id, entry.thumbnailUrl]);

  const showImg =
    entry.isAvailable && isSafeHttpUrl(entry.thumbnailUrl) && !imgFailed;

  return (
    <div className="playlist-entry-thumb" aria-hidden="true">
      {showImg ? (
        <img
          src={entry.thumbnailUrl ?? undefined}
          alt=""
          className="playlist-entry-thumb-img"
          loading="lazy"
          referrerPolicy="no-referrer"
          onError={() => setImgFailed(true)}
        />
      ) : (
        <div className="playlist-entry-thumb-fallback">
          <FilmIcon className="playlist-entry-thumb-icon" />
        </div>
      )}
    </div>
  );
}

export function PlaylistPicker({
  playlist,
  isSimulatedPreview = false,
  isSubmitting = false,
  onSubmitSelection,
  onClose,
}: PlaylistPickerProps) {
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedPresetKey, setSelectedPresetKey] = useState<string>("best");
  const [selectedIds, setSelectedIds] = useState<Set<string>>(
    () =>
      new Set(
        playlist.entries
          .filter((entry) => entry.isAvailable)
          .map((entry) => entry.id),
      ),
  );

  useEffect(() => {
    setSelectedIds(
      new Set(
        playlist.entries
          .filter((entry) => entry.isAvailable)
          .map((entry) => entry.id),
      ),
    );
    setSearchQuery("");
  }, [playlist.id, playlist.entries]);

  const availableEntries = useMemo(
    () => playlist.entries.filter((entry) => entry.isAvailable),
    [playlist.entries],
  );

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const filteredEntries = useMemo(() => {
    if (!normalizedQuery) return playlist.entries;
    return playlist.entries.filter((entry) => {
      const titleMatch = entry.title.toLowerCase().includes(normalizedQuery);
      const uploaderMatch =
        entry.uploader?.toLowerCase().includes(normalizedQuery) ?? false;
      const indexMatch = String(entry.index).includes(normalizedQuery);
      return titleMatch || uploaderMatch || indexMatch;
    });
  }, [playlist.entries, normalizedQuery]);

  const selectedEntries = useMemo(
    () => availableEntries.filter((entry) => selectedIds.has(entry.id)),
    [availableEntries, selectedIds],
  );

  const selectedPreset =
    PLAYLIST_PRESETS.find((option) => option.key === selectedPresetKey) ??
    PLAYLIST_PRESETS[0];

  const unavailableCount = Math.max(
    0,
    playlist.totalCount - playlist.availableCount,
  );

  function toggleEntry(entryId: string) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(entryId)) {
        next.delete(entryId);
      } else {
        next.add(entryId);
      }
      return next;
    });
  }

  function handleSelectAll() {
    const scope = normalizedQuery
      ? filteredEntries.filter((entry) => entry.isAvailable)
      : availableEntries;
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const entry of scope) {
        next.add(entry.id);
      }
      return next;
    });
  }

  function handleClearSelection() {
    if (!normalizedQuery) {
      setSelectedIds(new Set());
      return;
    }
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const entry of filteredEntries) {
        next.delete(entry.id);
      }
      return next;
    });
  }

  function handleSubmit() {
    if (selectedEntries.length === 0 || isSubmitting) return;
    onSubmitSelection({
      playlistTitle: playlist.title,
      entries: selectedEntries,
      mode: selectedPreset.mode,
      preset: selectedPreset.preset,
      presetLabel: selectedPreset.label,
      extension: selectedPreset.extension,
    });
  }

  const filteredAvailableEntries = useMemo(
    () => filteredEntries.filter((entry) => entry.isAvailable),
    [filteredEntries],
  );

  const allAvailableSelected =
    availableEntries.length > 0 &&
    selectedEntries.length === availableEntries.length;

  const allFilteredAvailableSelected =
    filteredAvailableEntries.length > 0 &&
    filteredAvailableEntries.every((entry) => selectedIds.has(entry.id));

  return (
    <section
      className="card playlist-picker-card"
      aria-label={`Pemilih video playlist ${playlist.title}`}
    >
      <div className="playlist-picker-header">
        <div className="playlist-picker-heading">
          <div className="playlist-picker-badges">
            <span className="detected-platform-badge">
              <span
                className="dot"
                style={{ backgroundColor: YOUTUBE_COLOR }}
                aria-hidden="true"
              />
              <span>YouTube</span>
            </span>

            <span className="result-chip is-accent">
              <ListPlusIcon className="btn-icon-sm" />
              <span>Playlist</span>
            </span>

            {isSimulatedPreview ? (
              <span className="result-chip is-warning-chip">
                Preview Browser
              </span>
            ) : null}
          </div>

          <h3 className="playlist-picker-title" title={playlist.title}>
            {playlist.title}
          </h3>

          <div className="playlist-picker-meta">
            {playlist.uploader ? (
              <span className="media-preview-author">
                <UserIcon className="media-preview-meta-icon" />
                <span>{playlist.uploader}</span>
              </span>
            ) : null}

            <span className="media-stat-chip">
              {playlist.availableCount} video tersedia
            </span>

            {unavailableCount > 0 ? (
              <span className="media-stat-chip is-muted-chip">
                {unavailableCount} privat / terhapus
              </span>
            ) : null}
          </div>
        </div>

        {onClose ? (
          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label="Tutup daftar playlist"
            title="Tutup playlist"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        ) : null}
      </div>

      <div className="playlist-toolbar">
        <div className="playlist-search-wrap">
          <SearchIcon className="playlist-search-icon" />
          <input
            type="search"
            className="playlist-search-input"
            value={searchQuery}
            onChange={(event) => setSearchQuery(event.target.value)}
            placeholder="Cari judul video atau nomor urut di playlist..."
            aria-label="Cari judul video dalam playlist"
            disabled={isSubmitting}
          />
          {searchQuery ? (
            <button
              type="button"
              className="smart-url-clear-btn"
              onClick={() => setSearchQuery("")}
              aria-label="Bersihkan pencarian playlist"
            >
              <CloseIcon className="btn-icon-sm" />
            </button>
          ) : null}
        </div>

        <div className="playlist-select-actions">
          <button
            type="button"
            className="secondary-btn inline-btn playlist-toolbar-btn"
            onClick={handleSelectAll}
            disabled={
              isSubmitting ||
              availableEntries.length === 0 ||
              (normalizedQuery
                ? filteredAvailableEntries.length === 0 ||
                  allFilteredAvailableSelected
                : allAvailableSelected)
            }
          >
            <CheckCircleIcon className="btn-icon-sm" />
            <span>
              {normalizedQuery
                ? `Pilih Hasil (${filteredAvailableEntries.length})`
                : "Pilih Semua"}
            </span>
          </button>

          <button
            type="button"
            className="secondary-btn inline-btn playlist-toolbar-btn"
            onClick={handleClearSelection}
            disabled={isSubmitting || selectedIds.size === 0}
          >
            <span>Batal Pilih</span>
          </button>
        </div>
      </div>

      {filteredEntries.length === 0 ? (
        <div className="playlist-empty-state" role="status">
          <p className="muted">
            {playlist.entries.length === 0
              ? "Playlist ini belum memiliki video publik yang dapat ditampilkan."
              : `Tidak ada video yang cocok dengan kata kunci "${searchQuery}".`}
          </p>
          {searchQuery ? (
            <button
              type="button"
              className="secondary-btn playlist-toolbar-btn"
              onClick={() => setSearchQuery("")}
            >
              Tampilkan Semua Video
            </button>
          ) : null}
        </div>
      ) : (
        <div
          className="playlist-entry-list"
          role="list"
          aria-label="Daftar video dalam playlist"
        >
          {filteredEntries.map((entry) => {
            const isChecked = entry.isAvailable && selectedIds.has(entry.id);
            const durationText = formatDuration(entry.durationSeconds);

            return (
              <label
                key={`${entry.index}-${entry.id}`}
                role="listitem"
                className={`playlist-entry-row${isChecked ? " is-selected" : ""}${!entry.isAvailable ? " is-unavailable" : ""}`}
              >
                <input
                  type="checkbox"
                  className="playlist-entry-checkbox"
                  checked={isChecked}
                  disabled={!entry.isAvailable || isSubmitting}
                  onChange={() => toggleEntry(entry.id)}
                  aria-label={
                    entry.isAvailable
                      ? `Pilih video #${entry.index}: ${entry.title}`
                      : `Video #${entry.index} tidak tersedia: ${entry.title}`
                  }
                />

                <span className="playlist-entry-index">#{entry.index}</span>

                <PlaylistEntryThumb entry={entry} />

                <div className="playlist-entry-info">
                  <span className="playlist-entry-title" title={entry.title}>
                    {entry.title}
                  </span>

                  <div className="playlist-entry-sub">
                    {entry.uploader ? <span>{entry.uploader}</span> : null}
                    {!entry.isAvailable ? (
                      <span className="playlist-unavailable-pill">
                        Tidak tersedia (Privat / Dihapus)
                      </span>
                    ) : null}
                  </div>
                </div>

                {durationText ? (
                  <span
                    className="playlist-entry-duration"
                    aria-label={`Durasi ${durationText}`}
                  >
                    {durationText}
                  </span>
                ) : null}
              </label>
            );
          })}
        </div>
      )}

      <div className="playlist-picker-footer">
        <div className="playlist-preset-block">
          <span className="batch-preset-label">Kualitas unduhan batch:</span>
          <div
            className="batch-preset-pills"
            role="radiogroup"
            aria-label="Pilih preset kualitas untuk video playlist terpilih"
          >
            {PLAYLIST_PRESETS.map((option) => {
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
            <strong>{selectedEntries.length}</strong> dari{" "}
            {playlist.availableCount} video tersedia dipilih (
            {selectedPreset.label} • {selectedPreset.extension.toUpperCase()})
          </span>

          <button
            type="button"
            className="primary-btn inline-btn playlist-submit-btn"
            onClick={handleSubmit}
            disabled={selectedEntries.length === 0 || isSubmitting}
          >
            <DownloadIcon className="btn-icon-sm" />
            <span>
              {isSubmitting
                ? "Memasukkan ke Antrean..."
                : `Unduh ${selectedEntries.length} Video Terpilih`}
            </span>
          </button>
        </div>
      </div>
    </section>
  );
}
