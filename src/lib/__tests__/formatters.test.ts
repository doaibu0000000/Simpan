import { describe, expect, it } from "vitest";
import {
  formatBytes,
  formatDuration,
  formatEta,
  formatMediaKindLabel,
  formatPercent,
  formatPresetLabel,
  formatRelativeTimestamp,
  formatSpeed,
} from "../formatters";

describe("formatters", () => {
  it("formatBytes memformat ukuran file B/KB/MB/GB dengan koma desimal Indonesia", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1,5 KB");
    expect(formatBytes(250 * 1024)).toBe("250 KB");
    expect(formatBytes(24.8 * 1024 * 1024)).toBe("24,8 MB");
    expect(formatBytes(1.25 * 1024 * 1024 * 1024)).toBe("1,25 GB");

    expect(formatBytes(null)).toBeNull();
    expect(formatBytes(undefined)).toBeNull();
    expect(formatBytes(-10)).toBeNull();
    expect(formatBytes(Number.NaN)).toBeNull();
  });

  it("formatDuration memformat detik menjadi MM:SS dan H:MM:SS", () => {
    expect(formatDuration(0)).toBe("00:00");
    expect(formatDuration(184)).toBe("03:04");
    expect(formatDuration(3735)).toBe("1:02:15");
    expect(formatDuration(null)).toBeNull();
    expect(formatDuration(-5)).toBeNull();
  });

  it("formatSpeed dan formatEta menangani nilai standar, sub-detik, dan null", () => {
    expect(formatSpeed(512)).toBe("512 B/s");
    expect(formatSpeed(2.5 * 1024 * 1024)).toBe("2,5 MB/s");
    expect(formatSpeed(null)).toBeNull();

    expect(formatEta(0.4)).toBe("< 1 dtk");
    expect(formatEta(12)).toBe("00:12");
    expect(formatEta(3735)).toBe("1:02:15");
    expect(formatEta(null)).toBeNull();
  });

  it("formatPercent menjepit nilai ke rentang 0-100%", () => {
    expect(formatPercent(0)).toBe("0%");
    expect(formatPercent(-15)).toBe("0%");
    expect(formatPercent(42.56)).toBe("42,6%");
    expect(formatPercent(100)).toBe("100%");
    expect(formatPercent(130)).toBe("100%");
    expect(formatPercent(null)).toBe("0%");
  });

  it("formatPresetLabel dan formatMediaKindLabel mencakup semua varian domain", () => {
    expect(formatPresetLabel({ type: "best" })).toBe("Terbaik");
    expect(formatPresetLabel({ type: "p1080" })).toBe("1080p HD");
    expect(formatPresetLabel({ type: "p720" })).toBe("720p HD");
    expect(formatPresetLabel({ type: "p480" })).toBe("480p SD");
    expect(formatPresetLabel({ type: "audio_mp3" })).toBe("Audio MP3");
    expect(formatPresetLabel({ type: "audio_m4a" })).toBe("Audio M4A");
    expect(formatPresetLabel({ type: "custom", formatId: "137" })).toBe(
      "Format #137",
    );

    expect(formatMediaKindLabel("video")).toBe("Video");
    expect(formatMediaKindLabel("audio")).toBe("Audio");
    expect(formatMediaKindLabel("playlist")).toBe("Playlist");
    expect(formatMediaKindLabel("carousel")).toBe("Carousel");
  });

  it("formatRelativeTimestamp menampilkan label relatif yang konsisten", () => {
    const baseNow = new Date(2026, 11, 24, 10, 0, 0).getTime();
    expect(formatRelativeTimestamp(baseNow - 10_000, baseNow)).toBe("Baru saja");
    expect(formatRelativeTimestamp(baseNow - 12 * 60_000, baseNow)).toBe(
      "12 menit lalu",
    );
    expect(formatRelativeTimestamp(baseNow - 3 * 3_600_000, baseNow)).toBe(
      "3 jam lalu",
    );
    expect(
      formatRelativeTimestamp(
        new Date(2026, 11, 23, 8, 20, 0).getTime(),
        baseNow,
      ),
    ).toContain("Kemarin");
  });
});
