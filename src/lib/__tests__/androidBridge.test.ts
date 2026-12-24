import { describe, expect, it } from "vitest";
import {
  parseYtDlpMetadataJson,
  parseYtDlpPlaylistJson,
} from "../androidBridge";
import { detectPlatformInBrowser } from "../platformFallback";

describe("androidBridge yt-dlp JSON parsers", () => {
  it("normalizes single-video yt-dlp JSON into media info, presets, and subtitles", () => {
    const detected = detectPlatformInBrowser(
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    );
    expect(detected.parsed).not.toBeNull();

    const raw = JSON.stringify({
      id: "dQw4w9WgXcQ",
      title: "Sample 1080p Clip",
      uploader: "Simpan Channel",
      duration: 212,
      thumbnail: "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
      formats: [
        {
          format_id: "137",
          ext: "mp4",
          width: 1920,
          height: 1080,
          fps: 60,
          vcodec: "avc1",
          acodec: "none",
          filesize: 25_000_000,
        },
        {
          format_id: "140",
          ext: "m4a",
          vcodec: "none",
          acodec: "mp4a",
          abr: 128,
          filesize: 3_200_000,
        },
      ],
      subtitles: {
        en: [{ name: "English", ext: "vtt" }],
      },
    });

    const result = parseYtDlpMetadataJson(raw, detected.parsed!);
    expect(result.ok).toBe(true);
    expect(result.media?.title).toBe("Sample 1080p Clip");
    expect(result.media?.subtitles).toHaveLength(1);
    expect(result.presets.map((p) => p.preset.type)).toEqual([
      "best",
      "p1080",
      "p720",
      "p480",
      "audio_mp3",
      "audio_m4a",
    ]);
    expect(result.presets[0].estimatedFilesizeBytes).toBe(28_200_000);
  });

  it("extracts Instagram carousel entries and YouTube playlists cleanly", () => {
    const igDetected = detectPlatformInBrowser(
      "https://www.instagram.com/p/Cx9AbC12345/",
    );
    const igRaw = JSON.stringify({
      id: "Cx9AbC12345",
      title: "Trip Carousel",
      entries: [
        { id: "c1", title: "Clip 1", height: 1080, ext: "mp4", duration: 12 },
        { id: "c2", title: "Clip 2", height: 720, ext: "mp4", duration: 15 },
      ],
    });
    const igRes = parseYtDlpMetadataJson(igRaw, igDetected.parsed!);
    expect(igRes.ok).toBe(true);
    expect(igRes.carouselItems).toHaveLength(2);
    expect(igRes.media?.kind).toBe("carousel");

    const plDetected = detectPlatformInBrowser(
      "https://www.youtube.com/playlist?list=PLSimpan123",
    );
    const plRaw = JSON.stringify({
      id: "PLSimpan123",
      title: "Demo Playlist",
      entries: [
        { id: "vid1", title: "Video 1", duration: 60 },
        { id: "vid2", title: "[Private video]" },
      ],
    });
    const plRes = parseYtDlpPlaylistJson(plRaw, plDetected.parsed!);
    expect(plRes.ok).toBe(true);
    expect(plRes.playlist?.totalCount).toBe(2);
    expect(plRes.playlist?.availableCount).toBe(1);
    expect(plRes.playlist?.entries[1].isAvailable).toBe(false);
  });

  it("infers video/audio flags when vcodec/acodec are omitted (X, Facebook, Instagram, Pinterest)", () => {
    const xDetected = detectPlatformInBrowser(
      "https://x.com/SpaceX/status/1845442658397049011",
    );
    const raw = JSON.stringify({
      id: "1845442658397049011",
      title: "SpaceX Catch",
      thumbnails: [{ url: "https://pbs.twimg.com/thumb-hd.jpg", width: 1280 }],
      formats: [
        {
          format_id: "http-2176",
          ext: "mp4",
          width: 1280,
          height: 720,
          filesize_approx: 9_500_000,
        },
      ],
    });
    const res = parseYtDlpMetadataJson(raw, xDetected.parsed!);
    expect(res.ok).toBe(true);
    expect(res.media?.thumbnailUrl).toBe("https://pbs.twimg.com/thumb-hd.jpg");
    expect(res.media?.formats[0].hasVideo).toBe(true);
    expect(res.media?.formats[0].hasAudio).toBe(true);
    expect(res.presets[0].estimatedFilesizeBytes).toBe(9_500_000);
    expect(res.presets[0].matchedFormatId).toBe("http-2176");

    // Verify new Facebook & Pinterest regional link variants
    expect(
      detectPlatformInBrowser("https://www.facebook.com/share/p/1A2b3C4d/")
        .supported,
    ).toBe(true);
    expect(
      detectPlatformInBrowser("https://www.facebook.com/videos/10153231379946729")
        .supported,
    ).toBe(true);
    expect(
      detectPlatformInBrowser("https://www.pinterest.co.id/pin/140806224162181/")
        .supported,
    ).toBe(true);
  });
});
