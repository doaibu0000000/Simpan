import { useEffect, useMemo, useState } from "react";
import { formatBytes, formatDuration } from "../lib/formatters";
import {
  PLATFORM_LIST,
  type CarouselMediaItem,
  type DownloadQualityPreset,
  type MediaInfo,
  type PlaylistEntry,
  type PlaylistInfo,
  type QualityPresetOption,
  type SubtitleDownloadMode,
} from "../types";
import {
  CloseIcon,
  DownloadTrayIcon,
  FilmIcon,
  MusicIcon,
  SubtitlesIcon,
} from "./Icons";

export interface SingleFormatChoice {
  preset: DownloadQualityPreset;
  subtitleMode: SubtitleDownloadMode;
  subtitleLang: string | null;
  includeAutoSubtitles: boolean;
}

export interface DownloadOptionsModalProps {
  open: boolean;
  media: MediaInfo | null;
  presets: QualityPresetOption[];
  carouselItems: CarouselMediaItem[];
  playlist: PlaylistInfo | null;
  defaultSubtitleMode?: SubtitleDownloadMode;
  defaultSubtitleLang?: string;
  onClose: () => void;
  onSelectSingle: (choice: SingleFormatChoice) => void;
  onSelectCarousel: (items: CarouselMediaItem[], preset: DownloadQualityPreset) => void;
  onSelectPlaylist: (entries: PlaylistEntry[], preset: DownloadQualityPreset) => void;
  onLoadPlaylist?: () => void;
  canLoadPlaylist?: boolean;
  isLoadingPlaylist?: boolean;
}

const MULTI_PRESET_OPTIONS: ReadonlyArray<{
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

export function DownloadOptionsModal({
  open,
  media,
  presets,
  carouselItems,
  playlist,
  defaultSubtitleMode = "none",
  defaultSubtitleLang = "id,en",
  onClose,
  onSelectSingle,
  onSelectCarousel,
  onSelectPlaylist,
  onLoadPlaylist,
  canLoadPlaylist = false,
  isLoadingPlaylist = false,
}: DownloadOptionsModalProps) {
  const [activeTab, setActiveTab] = useState<"videos" | "audio">("videos");
  const [subtitleMode, setSubtitleMode] =
    useState<SubtitleDownloadMode>(defaultSubtitleMode);
  const [subtitleLang, setSubtitleLang] = useState<string>(defaultSubtitleLang);
  const [selectedPlaylistIds, setSelectedPlaylistIds] = useState<Set<string>>(
    () => new Set(),
  );
  const [selectedCarouselIndexes, setSelectedCarouselIndexes] = useState<
    Set<number>
  >(() => new Set());
  const [multiPresetKey, setMultiPresetKey] =
    useState<DownloadQualityPreset["type"]>("best");
  const [playlistFilter, setPlaylistFilter] = useState("");
  const [thumbFailed, setThumbFailed] = useState(false);

  useEffect(() => {
    if (!open) return;
    setActiveTab("videos");
    setThumbFailed(false);
    setPlaylistFilter("");
    setMultiPresetKey("best");
    setSubtitleMode(defaultSubtitleMode);
    if (media && media.subtitles.length > 0) {
      setSubtitleLang(media.subtitles[0].lang);
    } else {
      setSubtitleLang(defaultSubtitleLang);
    }
  }, [open, media, defaultSubtitleMode, defaultSubtitleLang]);

  useEffect(() => {
    if (playlist) {
      setSelectedPlaylistIds(
        new Set(playlist.entries.filter((e) => e.isAvailable).map((e) => e.id)),
      );
    }
  }, [playlist]);

  useEffect(() => {
    if (carouselItems.length > 1) {
      setSelectedCarouselIndexes(new Set(carouselItems.map((c) => c.index)));
    }
  }, [carouselItems]);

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

  const videoPresets = useMemo(
    () => presets.filter((item) => !item.isAudioOnly),
    [presets],
  );
  const audioPresets = useMemo(
    () => presets.filter((item) => item.isAudioOnly),
    [presets],
  );

  const filteredPlaylistEntries = useMemo(() => {
    if (!playlist) return [];
    const needle = playlistFilter.trim().toLowerCase();
    if (!needle) return playlist.entries;
    return playlist.entries.filter((entry) =>
      entry.title.toLowerCase().includes(needle),
    );
  }, [playlist, playlistFilter]);

  if (!open || (!media && !playlist)) {
    return null;
  }

  const isPlaylistMode = Boolean(playlist);
  const isCarouselMode = !isPlaylistMode && carouselItems.length > 1;

  const platformMeta = media
    ? PLATFORM_LIST.find((p) => p.id === media.platform)
    : PLATFORM_LIST.find((p) => p.id === "youtube");
  const durationLabel = media ? formatDuration(media.durationSeconds) : null;
  const selectedSubTrack = media?.subtitles.find((s) => s.lang === subtitleLang);

  const selectedMultiPreset =
    MULTI_PRESET_OPTIONS.find((opt) => opt.value === multiPresetKey)?.preset ?? {
      type: "best",
    };

  return (
    <div
      className="modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-label="Download options"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="modal-card">
        <div className="modal-header">
          <h2 className="modal-title">
            {isPlaylistMode
              ? "Select playlist videos"
              : isCarouselMode
                ? "Select carousel items"
                : "Choose quality"}
          </h2>
          <button
            type="button"
            className="modal-close-btn"
            onClick={onClose}
            aria-label="Close"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>

        <div className="modal-body">
          {/* Media or Playlist summary header */}
          <div className="media-summary-head">
            <div className="media-summary-thumb" aria-hidden="true">
              {media?.thumbnailUrl && !thumbFailed ? (
                <img
                  src={media.thumbnailUrl}
                  alt=""
                  referrerPolicy="no-referrer"
                  onError={() => setThumbFailed(true)}
                />
              ) : (
                <FilmIcon className="dl-thumb-fallback-icon" />
              )}
            </div>
            <div className="media-summary-info">
              <h3 className="media-summary-title">
                {playlist ? playlist.title : media?.title}
              </h3>
              <div className="media-summary-meta">
                {platformMeta ? (
                  <span
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 5,
                    }}
                  >
                    <span
                      className="platform-dot"
                      style={{ backgroundColor: platformMeta.color }}
                    />
                    {platformMeta.name}
                  </span>
                ) : null}
                {playlist ? (
                  <span>
                    &middot; {playlist.availableCount} of {playlist.totalCount}{" "}
                    available
                  </span>
                ) : (
                  <>
                    {media?.uploader ? <span>&middot; {media.uploader}</span> : null}
                    {durationLabel ? <span>&middot; {durationLabel}</span> : null}
                  </>
                )}
              </div>
              {canLoadPlaylist && onLoadPlaylist && !isPlaylistMode ? (
                <div>
                  <button
                    type="button"
                    className="status-pill-link"
                    disabled={isLoadingPlaylist}
                    onClick={onLoadPlaylist}
                  >
                    {isLoadingPlaylist
                      ? "Loading playlist..."
                      : "This link belongs to a playlist — Load full playlist"}
                  </button>
                </div>
              ) : null}
            </div>
          </div>

          {isPlaylistMode && playlist ? (
            <>
              <div className="field-row">
                <input
                  type="search"
                  className="field-input"
                  placeholder="Filter playlist videos..."
                  value={playlistFilter}
                  onChange={(e) => setPlaylistFilter(e.target.value)}
                />
                <button
                  type="button"
                  className="btn-secondary"
                  style={{ whiteSpace: "nowrap" }}
                  onClick={() => {
                    const available = playlist.entries.filter((e) => e.isAvailable);
                    if (selectedPlaylistIds.size === available.length) {
                      setSelectedPlaylistIds(new Set());
                    } else {
                      setSelectedPlaylistIds(new Set(available.map((e) => e.id)));
                    }
                  }}
                >
                  {selectedPlaylistIds.size === playlist.availableCount
                    ? "Deselect all"
                    : "Select all"}
                </button>
              </div>

              <div className="picker-list">
                {filteredPlaylistEntries.map((entry) => {
                  const checked = selectedPlaylistIds.has(entry.id);
                  const dur = formatDuration(entry.durationSeconds);
                  return (
                    <label
                      key={entry.id}
                      className={`picker-item${entry.isAvailable ? "" : " is-disabled"}`}
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        disabled={!entry.isAvailable}
                        onChange={() => {
                          setSelectedPlaylistIds((prev) => {
                            const next = new Set(prev);
                            if (next.has(entry.id)) next.delete(entry.id);
                            else next.add(entry.id);
                            return next;
                          });
                        }}
                      />
                      <span className="picker-item-title" title={entry.title}>
                        {entry.index}. {entry.title}
                      </span>
                      {dur ? <span className="field-hint">{dur}</span> : null}
                    </label>
                  );
                })}
              </div>

              <div className="field-row">
                <label className="field-label" htmlFor="playlist-preset">
                  Quality
                </label>
                <select
                  id="playlist-preset"
                  className="field-select"
                  style={{ maxWidth: 220 }}
                  value={multiPresetKey}
                  onChange={(e) =>
                    setMultiPresetKey(
                      e.target.value as DownloadQualityPreset["type"],
                    )
                  }
                >
                  {MULTI_PRESET_OPTIONS.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
            </>
          ) : isCarouselMode ? (
            <>
              <div className="field-row">
                <span className="field-hint">
                  {selectedCarouselIndexes.size} of {carouselItems.length} clips
                  selected
                </span>
                <button
                  type="button"
                  className="btn-ghost-sm"
                  onClick={() => {
                    if (selectedCarouselIndexes.size === carouselItems.length) {
                      setSelectedCarouselIndexes(new Set());
                    } else {
                      setSelectedCarouselIndexes(
                        new Set(carouselItems.map((c) => c.index)),
                      );
                    }
                  }}
                >
                  {selectedCarouselIndexes.size === carouselItems.length
                    ? "Deselect all"
                    : "Select all"}
                </button>
              </div>

              <div className="picker-list">
                {carouselItems.map((item) => {
                  const checked = selectedCarouselIndexes.has(item.index);
                  const dur = formatDuration(item.durationSeconds);
                  return (
                    <label key={item.id} className="picker-item">
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => {
                          setSelectedCarouselIndexes((prev) => {
                            const next = new Set(prev);
                            if (next.has(item.index)) next.delete(item.index);
                            else next.add(item.index);
                            return next;
                          });
                        }}
                      />
                      <span className="picker-item-title">
                        #{item.index} {item.title}
                      </span>
                      {item.resolution ? (
                        <span className="dl-format-tag">{item.resolution}</span>
                      ) : null}
                      {dur ? <span className="field-hint">{dur}</span> : null}
                    </label>
                  );
                })}
              </div>

              <div className="field-row">
                <label className="field-label" htmlFor="carousel-preset">
                  Quality
                </label>
                <select
                  id="carousel-preset"
                  className="field-select"
                  style={{ maxWidth: 220 }}
                  value={multiPresetKey}
                  onChange={(e) =>
                    setMultiPresetKey(
                      e.target.value as DownloadQualityPreset["type"],
                    )
                  }
                >
                  {MULTI_PRESET_OPTIONS.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
            </>
          ) : (
            <>
              {/* Clean Videos / Audio Pivot tabs matching Video+Downloader */}
              <div className="pivot-tabs" role="tablist">
                <button
                  type="button"
                  role="tab"
                  aria-selected={activeTab === "videos"}
                  className={`pivot-tab${activeTab === "videos" ? " is-active" : ""}`}
                  onClick={() => setActiveTab("videos")}
                >
                  <FilmIcon className="btn-icon-sm" />
                  <span>Videos</span>
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={activeTab === "audio"}
                  className={`pivot-tab${activeTab === "audio" ? " is-active" : ""}`}
                  onClick={() => setActiveTab("audio")}
                >
                  <MusicIcon className="btn-icon-sm" />
                  <span>Audio</span>
                </button>
              </div>

              {activeTab === "videos" && media && media.subtitles.length > 0 ? (
                <div className="subtitle-inline-box">
                  <SubtitlesIcon className="btn-icon-sm" />
                  <span>Subtitles:</span>
                  <select
                    aria-label="Subtitle mode"
                    value={subtitleMode}
                    onChange={(e) =>
                      setSubtitleMode(e.target.value as SubtitleDownloadMode)
                    }
                  >
                    <option value="none">None</option>
                    <option value="srt_file">Save .SRT</option>
                    <option value="embed">Embed in video</option>
                  </select>
                  {subtitleMode !== "none" ? (
                    <select
                      aria-label="Subtitle language"
                      value={subtitleLang}
                      onChange={(e) => setSubtitleLang(e.target.value)}
                    >
                      {media.subtitles.map((sub) => (
                        <option key={`${sub.lang}-${sub.isAutoGenerated}`} value={sub.lang}>
                          {sub.label} ({sub.lang})
                          {sub.isAutoGenerated ? " · Auto" : ""}
                        </option>
                      ))}
                    </select>
                  ) : null}
                </div>
              ) : null}

              <div className="format-rows">
                {(activeTab === "videos" ? videoPresets : audioPresets).map(
                  (option) => {
                    const sizeText = formatBytes(option.estimatedFilesizeBytes);
                    return (
                      <div
                        key={`${option.preset.type}-${option.label}`}
                        className="format-row"
                      >
                        <div className="format-row-info">
                          <div className="format-row-title">
                            <span>{option.label}</span>
                            <span className="dl-format-tag">
                              {option.extension}
                            </span>
                          </div>
                          <span className="format-row-sub">
                            {sizeText ? `~${sizeText} · ` : ""}
                            {option.description}
                          </span>
                        </div>

                        <button
                          type="button"
                          className="btn-primary"
                          onClick={() =>
                            onSelectSingle({
                              preset: option.preset,
                              subtitleMode:
                                activeTab === "videos" ? subtitleMode : "none",
                              subtitleLang:
                                activeTab === "videos" && subtitleMode !== "none"
                                  ? subtitleLang
                                  : null,
                              includeAutoSubtitles: Boolean(
                                selectedSubTrack?.isAutoGenerated,
                              ),
                            })
                          }
                        >
                          <DownloadTrayIcon className="btn-icon-sm" />
                          <span>Download</span>
                        </button>
                      </div>
                    );
                  },
                )}
              </div>
            </>
          )}
        </div>

        {isPlaylistMode && playlist ? (
          <div className="modal-footer">
            <button type="button" className="btn-secondary" onClick={onClose}>
              Cancel
            </button>
            <button
              type="button"
              className="btn-primary"
              disabled={selectedPlaylistIds.size === 0}
              onClick={() => {
                const chosen = playlist.entries.filter((e) =>
                  selectedPlaylistIds.has(e.id),
                );
                onSelectPlaylist(chosen, selectedMultiPreset);
              }}
            >
              <DownloadTrayIcon className="btn-icon-sm" />
              <span>Download {selectedPlaylistIds.size} videos</span>
            </button>
          </div>
        ) : isCarouselMode ? (
          <div className="modal-footer">
            <button type="button" className="btn-secondary" onClick={onClose}>
              Cancel
            </button>
            <button
              type="button"
              className="btn-primary"
              disabled={selectedCarouselIndexes.size === 0}
              onClick={() => {
                const chosen = carouselItems.filter((c) =>
                  selectedCarouselIndexes.has(c.index),
                );
                onSelectCarousel(chosen, selectedMultiPreset);
              }}
            >
              <DownloadTrayIcon className="btn-icon-sm" />
              <span>Download {selectedCarouselIndexes.size} items</span>
            </button>
          </div>
        ) : null}
      </div>
    </div>
  );
}
