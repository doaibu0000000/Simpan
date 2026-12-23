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
