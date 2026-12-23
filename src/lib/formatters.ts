import type { MediaKind } from "../types";

/**
 * Memformat durasi dalam detik menjadi string mudah dibaca (`03:04` atau `1:02:15`).
 */
export function formatDuration(seconds: number | null | undefined): string | null {
  if (seconds == null || !Number.isFinite(seconds) || seconds < 0) {
    return null;
  }

  const totalSeconds = Math.round(seconds);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const secs = totalSeconds % 60;

  const pad = (value: number) => String(value).padStart(2, "0");

  if (hours > 0) {
    return `${hours}:${pad(minutes)}:${pad(secs)}`;
  }

  return `${pad(minutes)}:${pad(secs)}`;
}

/**
 * Memformat ukuran file dalam byte menjadi format ringkas dengan pemisah desimal koma
 * (contoh: `24,8 MB`, `1,25 GB`, `850 KB`).
 */
export function formatBytes(bytes: number | null | undefined): string | null {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) {
    return null;
  }

  if (bytes < 1024) {
    return `${Math.round(bytes)} B`;
  }

  const kb = bytes / 1024;
  if (kb < 1024) {
    const formatted = kb >= 100 ? Math.round(kb).toString() : kb.toFixed(1).replace(".", ",");
    return `${formatted} KB`;
  }

  const mb = kb / 1024;
  if (mb < 1024) {
    const formatted = mb >= 100 ? Math.round(mb).toString() : mb.toFixed(1).replace(".", ",");
    return `${formatted} MB`;
  }

  const gb = mb / 1024;
  return `${gb.toFixed(2).replace(".", ",")} GB`;
}

/**
 * Memformat kecepatan unduhan dalam byte per detik menjadi string ringkas
 * (contoh: `2,5 MB/s`, `850 KB/s`, `512 B/s`).
 */
export function formatSpeed(bytesPerSec: number | null | undefined): string | null {
  const formattedBytes = formatBytes(bytesPerSec);
  if (!formattedBytes) {
    return null;
  }

  return `${formattedBytes}/s`;
}

/**
 * Memformat estimasi sisa waktu (ETA) dalam detik menjadi string mudah dibaca
 * (`00:12`, `03:04`, `1:02:15`, atau `< 1 dtk` bila di bawah 1 detik).
 */
export function formatEta(seconds: number | null | undefined): string | null {
  if (seconds == null || !Number.isFinite(seconds) || seconds < 0) {
    return null;
  }

  if (seconds > 0 && seconds < 1) {
    return "< 1 dtk";
  }

  return formatDuration(seconds);
}

/**
 * Memformat persentase progres unduhan (0–100) dengan koma desimal Indonesia.
 */
export function formatPercent(percent: number | null | undefined): string {
  if (percent == null || !Number.isFinite(percent)) {
    return "0%";
  }

  const clamped = Math.min(100, Math.max(0, percent));
  if (clamped <= 0) {
    return "0%";
  }
  if (clamped >= 100) {
    return "100%";
  }

  return `${clamped.toFixed(1).replace(".", ",")}%`;
}

/**
 * Mengubah enum `MediaKind` menjadi label ringkas untuk tampilan UI.
 */
export function formatMediaKindLabel(kind: MediaKind): string {
  switch (kind) {
    case "video":
      return "Video";
    case "audio":
      return "Audio";
    case "playlist":
      return "Playlist";
    case "carousel":
      return "Carousel";
  }
}
