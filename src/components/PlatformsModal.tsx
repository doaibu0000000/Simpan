import { useEffect } from "react";
import { PLATFORM_LIST, type Platform } from "../types";
import { CloseIcon } from "./Icons";

export interface PlatformsModalProps {
  open: boolean;
  onClose: () => void;
  onTryExample: (url: string) => void;
}

const PLATFORM_DETAILS: Record<
  Platform,
  { summary: string; example: string }
> = {
  tiktok: {
    summary: "Vertical 9:16 videos, Sound MP3/M4A, vm/vt short links",
    example: "https://www.tiktok.com/@creator/video/7345678901234567890",
  },
  youtube: {
    summary: "Up to 4K video, Audio MP3/M4A, .SRT/Embed subtitles, Playlists",
    example: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
  },
  instagram: {
    summary: "Reels HD & multi-clip Carousel picker",
    example: "https://www.instagram.com/reel/Cx9AbC12345/",
  },
  facebook: {
    summary: "Watch, Reels, public page clips, fb.watch links",
    example: "https://www.facebook.com/reel/987654321098765",
  },
  x: {
    summary: "Public videos & animated GIFs (x.com / twitter.com)",
    example: "https://x.com/rustlang/status/1890123456789012345",
  },
  pinterest: {
    summary: "Video Pins, animated GIFs, pin.it short links",
    example: "https://www.pinterest.com/pin/1234567890123456/",
  },
  threads: {
    summary: "Single videos & multi-media posts",
    example: "https://www.threads.com/@simpan/post/CuX_uyAB012",
  },
};

export function PlatformsModal({
  open,
  onClose,
  onTryExample,
}: PlatformsModalProps) {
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

  if (!open) return null;

  return (
    <div
      className="modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-label="Supported platforms"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="modal-card">
        <div className="modal-header">
          <h2 className="modal-title">7 Supported Platforms</h2>
          <button
            type="button"
            className="modal-close-btn"
            onClick={onClose}
            aria-label="Close platforms guide"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>

        <div className="modal-body">
          <p className="field-hint" style={{ margin: 0 }}>
            Simpan supports public, non-DRM video and audio locally via{" "}
            <code>yt-dlp</code> and <code>FFmpeg</code> — 100% free, no accounts
            or daily limits.
          </p>

          <div className="platform-list-grid">
            {PLATFORM_LIST.map((platform) => {
              const info = PLATFORM_DETAILS[platform.id];
              return (
                <div key={platform.id} className="platform-card-row">
                  <div style={{ minWidth: 0 }}>
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: 7,
                        fontWeight: 600,
                        fontSize: 13.5,
                      }}
                    >
                      <span
                        className="platform-dot"
                        style={{ backgroundColor: platform.color }}
                      />
                      <span>{platform.name}</span>
                    </div>
                    <div className="field-hint">{info.summary}</div>
                  </div>
                  <button
                    type="button"
                    className="btn-ghost-sm"
                    onClick={() => {
                      onTryExample(info.example);
                      onClose();
                    }}
                  >
                    Try example
                  </button>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
