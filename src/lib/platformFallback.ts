import {
  PLATFORM_LIST,
  type BatchInvalidItem,
  type BatchParsedItem,
  type BatchUrlParseReport,
  type MediaKind,
  type ParsedPlatformUrl,
  type Platform,
  type PlatformDetectionResponse,
} from "../types";

const PLATFORM_NAMES = new Map<Platform, string>(
  PLATFORM_LIST.map((item) => [item.id, item.name]),
);

function hostMatches(host: string, domain: string): boolean {
  const normalizedHost = host.replace(/\.+$/, "").toLowerCase();
  const normalizedDomain = domain.replace(/\.+$/, "").toLowerCase();
  return (
    normalizedHost === normalizedDomain ||
    normalizedHost.endsWith(`.${normalizedDomain}`)
  );
}

function parseHttpUrl(raw: string): URL | null {
  const trimmed = raw.trim().replace(/^<+|>+$/g, "");
  if (!trimmed || /\s/.test(trimmed)) {
    return null;
  }

  let candidate = trimmed;
  if (!trimmed.includes("://")) {
    const beforeSlash = trimmed.split("/")[0] ?? "";
    if ((beforeSlash.includes(":") && !beforeSlash.includes(".")) || !beforeSlash.includes(".")) {
      return null;
    }
    candidate = `https://${trimmed}`;
  }

  try {
    const parsed = new URL(candidate);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return null;
    }
    if (!parsed.hostname || !parsed.hostname.includes(".")) {
      return null;
    }
    return parsed;
  } catch {
    return null;
  }
}

function segmentsOf(url: URL): string[] {
  return url.pathname.split("/").filter(Boolean);
}

function ok(parsed: ParsedPlatformUrl): PlatformDetectionResponse {
  return {
    supported: true,
    parsed,
    errorCode: null,
    message: null,
  };
}

function detectKnownHost(host: string): Platform | null {
  if (
    hostMatches(host, "youtube.com") ||
    hostMatches(host, "youtu.be") ||
    hostMatches(host, "youtube-nocookie.com")
  ) {
    return "youtube";
  }
  if (hostMatches(host, "tiktok.com")) return "tiktok";
  if (hostMatches(host, "instagram.com") || hostMatches(host, "instagr.am")) {
    return "instagram";
  }
  if (hostMatches(host, "threads.net") || hostMatches(host, "threads.com")) {
    return "threads";
  }
  if (hostMatches(host, "facebook.com") || hostMatches(host, "fb.watch")) {
    return "facebook";
  }
  if (hostMatches(host, "x.com") || hostMatches(host, "twitter.com")) return "x";
  if (
    hostMatches(host, "pin.it") ||
    /(^|\.)pinterest\.[a-z.]{2,6}$/i.test(host)
  ) {
    return "pinterest";
  }
  return null;
}

function makeParsed(
  platform: Platform,
  originalUrl: string,
  normalizedUrl: string,
  contentId: string | null,
  options?: {
    kindHint?: MediaKind;
    isShortLink?: boolean;
    hasPlaylist?: boolean;
    playlistId?: string | null;
  },
): ParsedPlatformUrl {
  return {
    platform,
    originalUrl,
    normalizedUrl,
    contentId,
    kindHint: options?.kindHint ?? "video",
    isShortLink: options?.isShortLink ?? false,
    hasPlaylist: options?.hasPlaylist ?? false,
    playlistId: options?.playlistId ?? null,
  };
}

function parseYouTube(url: URL, originalUrl: string): ParsedPlatformUrl | null {
  const host = url.hostname.toLowerCase();
  const segments = segmentsOf(url);
  const rawList = url.searchParams.get("list")?.trim() || null;
  const playlistId =
    rawList && /^[A-Za-z0-9_-]{2,128}$/.test(rawList) ? rawList : null;

  if (hostMatches(host, "youtu.be")) {
    const id = segments[0];
    if (!id || !/^[A-Za-z0-9_-]{11}$/.test(id)) return null;
    const normalizedUrl = playlistId
      ? `https://www.youtube.com/watch?v=${id}&list=${playlistId}`
      : `https://www.youtube.com/watch?v=${id}`;
    return makeParsed("youtube", originalUrl, normalizedUrl, id, {
      isShortLink: true,
      hasPlaylist: Boolean(playlistId),
      playlistId,
    });
  }

  const first = segments[0];
  if (first === "watch") {
    const id = url.searchParams.get("v")?.trim();
    if (!id || !/^[A-Za-z0-9_-]{11}$/.test(id)) return null;
    const normalizedUrl = playlistId
      ? `https://www.youtube.com/watch?v=${id}&list=${playlistId}`
      : `https://www.youtube.com/watch?v=${id}`;
    return makeParsed("youtube", originalUrl, normalizedUrl, id, {
      hasPlaylist: Boolean(playlistId),
      playlistId,
    });
  }
  if (first === "shorts" && segments[1] && /^[A-Za-z0-9_-]{11}$/.test(segments[1])) {
    return makeParsed(
      "youtube",
      originalUrl,
      `https://www.youtube.com/shorts/${segments[1]}`,
      segments[1],
      { hasPlaylist: Boolean(playlistId), playlistId },
    );
  }
  if (
    (first === "live" || first === "embed" || first === "v") &&
    segments[1] &&
    /^[A-Za-z0-9_-]{11}$/.test(segments[1])
  ) {
    const normalizedUrl = playlistId
      ? `https://www.youtube.com/watch?v=${segments[1]}&list=${playlistId}`
      : `https://www.youtube.com/watch?v=${segments[1]}`;
    return makeParsed("youtube", originalUrl, normalizedUrl, segments[1], {
      hasPlaylist: Boolean(playlistId),
      playlistId,
    });
  }
  if (first === "playlist" && playlistId) {
    return makeParsed(
      "youtube",
      originalUrl,
      `https://www.youtube.com/playlist?list=${playlistId}`,
      playlistId,
      { kindHint: "playlist", hasPlaylist: true, playlistId },
    );
  }
  return null;
}

function parseTikTok(url: URL, originalUrl: string): ParsedPlatformUrl | null {
  const host = url.hostname.toLowerCase();
  const segments = segmentsOf(url);

  if (host === "vm.tiktok.com" || host === "vt.tiktok.com") {
    if (segments.length === 1 && /^[A-Za-z0-9_-]{4,32}$/.test(segments[0])) {
      return makeParsed(
        "tiktok",
        originalUrl,
        `https://${host}/${segments[0]}`,
        segments[0],
        { isShortLink: true },
      );
    }
    return null;
  }

  if (host !== "tiktok.com" && host !== "www.tiktok.com" && host !== "m.tiktok.com") {
    return null;
  }

  if (
    segments.length === 2 &&
    segments[0] === "t" &&
    /^[A-Za-z0-9_-]{4,32}$/.test(segments[1])
  ) {
    return makeParsed(
      "tiktok",
      originalUrl,
      `https://www.tiktok.com/t/${segments[1]}`,
      segments[1],
      { isShortLink: true },
    );
  }

  if (
    segments.length === 3 &&
    /^@[A-Za-z0-9_.-]{1,64}$/.test(segments[0]) &&
    (segments[1] === "video" || segments[1] === "photo") &&
    /^\d{5,32}$/.test(segments[2])
  ) {
    return makeParsed(
      "tiktok",
      originalUrl,
      `https://www.tiktok.com/${segments[0]}/${segments[1]}/${segments[2]}`,
      segments[2],
      { kindHint: segments[1] === "photo" ? "carousel" : "video" },
    );
  }

  if (segments.length === 2 && host === "m.tiktok.com" && segments[0] === "v") {
    const id = segments[1].replace(/\.html$/i, "");
    if (/^\d{5,32}$/.test(id)) {
      return makeParsed(
        "tiktok",
        originalUrl,
        `https://m.tiktok.com/v/${id}.html`,
        id,
      );
    }
  }
  return null;
}

function parseInstagram(url: URL, originalUrl: string): ParsedPlatformUrl | null {
  const host = url.hostname.toLowerCase();
  const isShort = hostMatches(host, "instagr.am");
  const segments = segmentsOf(url);
  if (segments.length < 2) return null;

  const [first, second, third] = segments;
  if ((first === "reel" || first === "reels") && /^[A-Za-z0-9_-]{5,64}$/.test(second)) {
    return makeParsed(
      "instagram",
      originalUrl,
      `https://www.instagram.com/reel/${second}/`,
      second,
      { isShortLink: isShort },
    );
  }
  if (first === "p" && /^[A-Za-z0-9_-]{5,64}$/.test(second)) {
    return makeParsed(
      "instagram",
      originalUrl,
      `https://www.instagram.com/p/${second}/`,
      second,
      { kindHint: "carousel", isShortLink: isShort },
    );
  }
  if (first === "tv" && /^[A-Za-z0-9_-]{5,64}$/.test(second)) {
    return makeParsed(
      "instagram",
      originalUrl,
      `https://www.instagram.com/tv/${second}/`,
      second,
      { isShortLink: isShort },
    );
  }
  if (first === "share") {
    if ((second === "reel" || second === "p" || second === "tv") && third && /^[A-Za-z0-9_-]{4,64}$/.test(third)) {
      return makeParsed(
        "instagram",
        originalUrl,
        `https://www.instagram.com/share/${second}/${third}/`,
        third,
        { kindHint: second === "p" ? "carousel" : "video", isShortLink: true },
      );
    }
    if (segments.length === 2 && /^[A-Za-z0-9_-]{4,64}$/.test(second)) {
      return makeParsed(
        "instagram",
        originalUrl,
        `https://www.instagram.com/share/${second}/`,
        second,
        { isShortLink: true },
      );
    }
  }
  if (
    third &&
    /^[A-Za-z0-9_.]{1,30}$/.test(first) &&
    (second === "reel" || second === "reels" || second === "p" || second === "tv") &&
    /^[A-Za-z0-9_-]{5,64}$/.test(third)
  ) {
    const canonical = second === "reels" ? "reel" : second;
    return makeParsed(
      "instagram",
      originalUrl,
      `https://www.instagram.com/${canonical}/${third}/`,
      third,
      { kindHint: canonical === "p" ? "carousel" : "video", isShortLink: isShort },
    );
  }
  return null;
}

function parseThreads(url: URL, originalUrl: string): ParsedPlatformUrl | null {
  const segments = segmentsOf(url);
  if (
    segments.length >= 3 &&
    /^@[A-Za-z0-9_.]{1,30}$/.test(segments[0]) &&
    segments[1] === "post" &&
    /^[A-Za-z0-9_-]{5,64}$/.test(segments[2])
  ) {
    return makeParsed(
      "threads",
      originalUrl,
      `https://www.threads.com/${segments[0]}/post/${segments[2]}`,
      segments[2],
    );
  }
  if (
    segments.length >= 2 &&
    (segments[0] === "t" || segments[0] === "post") &&
    /^[A-Za-z0-9_-]{5,64}$/.test(segments[1])
  ) {
    return makeParsed(
      "threads",
      originalUrl,
      `https://www.threads.com/${segments[0]}/${segments[1]}`,
      segments[1],
      { isShortLink: segments[0] === "t" },
    );
  }
  return null;
}

function parseFacebook(url: URL, originalUrl: string): ParsedPlatformUrl | null {
  const host = url.hostname.toLowerCase();
  const segments = segmentsOf(url);

  if (host === "fb.watch" || host === "www.fb.watch") {
    if (segments.length === 1 && /^[A-Za-z0-9_-]{4,64}$/.test(segments[0])) {
      return makeParsed(
        "facebook",
        originalUrl,
        `https://fb.watch/${segments[0]}`,
        segments[0],
        { isShortLink: true },
      );
    }
    return null;
  }

  if (
    host !== "facebook.com" &&
    host !== "www.facebook.com" &&
    host !== "m.facebook.com" &&
    host !== "web.facebook.com"
  ) {
    return null;
  }

  if (
    (segments.length === 1 && (segments[0] === "watch" || segments[0] === "video.php")) ||
    (segments.length === 2 && segments[0] === "watch" && segments[1] === "live")
  ) {
    const v = url.searchParams.get("v")?.trim();
    if (v && /^\d{5,32}$/.test(v)) {
      return makeParsed(
        "facebook",
        originalUrl,
        `https://www.facebook.com/watch/?v=${v}`,
        v,
      );
    }
  }

  if (
    segments.length === 2 &&
    (segments[0] === "reel" || segments[0] === "reels" || segments[0] === "videos") &&
    /^\d{5,32}$/.test(segments[1])
  ) {
    const canonical = segments[0] === "videos" ? `https://www.facebook.com/watch/?v=${segments[1]}` : `https://www.facebook.com/reel/${segments[1]}`;
    return makeParsed(
      "facebook",
      originalUrl,
      canonical,
      segments[1],
    );
  }

  if (
    segments.length === 3 &&
    segments[0] === "share" &&
    (segments[1] === "r" || segments[1] === "v" || segments[1] === "p") &&
    /^[A-Za-z0-9_-]{4,64}$/.test(segments[2])
  ) {
    return makeParsed(
      "facebook",
      originalUrl,
      `https://www.facebook.com/share/${segments[1]}/${segments[2]}`,
      segments[2],
      { isShortLink: true },
    );
  }

  if (
    segments.length === 3 &&
    (segments[1] === "reel" || segments[1] === "reels") &&
    !/^(login|login\.php|watch|share|reel|reels|profile\.php)$/i.test(segments[0]) &&
    /^\d{5,32}$/.test(segments[2])
  ) {
    return makeParsed(
      "facebook",
      originalUrl,
      `https://www.facebook.com/reel/${segments[2]}`,
      segments[2],
    );
  }

  if (
    (segments.length === 3 || segments.length === 4) &&
    segments[1] === "videos" &&
    !/^(login|login\.php|watch|share|reel|reels|profile\.php)$/i.test(segments[0])
  ) {
    const id = segments[segments.length - 1];
    if (/^\d{5,32}$/.test(id)) {
      return makeParsed(
        "facebook",
        originalUrl,
        `https://www.facebook.com/${segments[0]}/videos/${id}`,
        id,
      );
    }
  }
  return null;
}

function parseX(url: URL, originalUrl: string): ParsedPlatformUrl | null {
  const host = url.hostname.toLowerCase();
  if (
    ![
      "x.com",
      "www.x.com",
      "mobile.x.com",
      "twitter.com",
      "www.twitter.com",
      "mobile.twitter.com",
    ].includes(host)
  ) {
    return null;
  }

  const segments = segmentsOf(url);
  if (
    segments[0] === "i" &&
    (segments[1] === "status" || segments[1] === "statuses") &&
    segments[2] &&
    /^\d{5,25}$/.test(segments[2])
  ) {
    return makeParsed(
      "x",
      originalUrl,
      `https://x.com/i/status/${segments[2]}`,
      segments[2],
    );
  }
  if (
    segments[0] === "i" &&
    segments[1] === "web" &&
    (segments[2] === "status" || segments[2] === "statuses") &&
    segments[3] &&
    /^\d{5,25}$/.test(segments[3])
  ) {
    return makeParsed(
      "x",
      originalUrl,
      `https://x.com/i/status/${segments[3]}`,
      segments[3],
    );
  }
  if (
    segments[0] &&
    /^[A-Za-z0-9_]{1,30}$/.test(segments[0]) &&
    !/^(home|explore|search|i|login|intent|hashtag|settings|messages)$/i.test(segments[0]) &&
    (segments[1] === "status" || segments[1] === "statuses") &&
    segments[2] &&
    /^\d{5,25}$/.test(segments[2])
  ) {
    return makeParsed(
      "x",
      originalUrl,
      `https://x.com/${segments[0]}/status/${segments[2]}`,
      segments[2],
    );
  }
  return null;
}

function parsePinterest(url: URL, originalUrl: string): ParsedPlatformUrl | null {
  const host = url.hostname.toLowerCase();
  const segments = segmentsOf(url);

  if (hostMatches(host, "pin.it")) {
    if (segments.length === 1 && /^[A-Za-z0-9_-]{4,32}$/.test(segments[0])) {
      return makeParsed(
        "pinterest",
        originalUrl,
        `https://pin.it/${segments[0]}`,
        segments[0],
        { isShortLink: true },
      );
    }
    return null;
  }

  if (segments[0] === "pin" && segments[1]) {
    const rawSegment = segments[1];
    const id = /^\d{5,32}$/.test(rawSegment)
      ? rawSegment
      : rawSegment.includes("--")
        ? rawSegment.slice(rawSegment.lastIndexOf("--") + 2)
        : null;
    if (id && /^\d{5,32}$/.test(id)) {
      return makeParsed(
        "pinterest",
        originalUrl,
        `https://www.pinterest.com/pin/${id}/`,
        id,
      );
    }
  }
  return null;
}

/**
 * Fallback deteksi URL ringan di mode browser preview Vite ketika Tauri IPC belum aktif.
 * Menjaga kontrak `PlatformDetectionResponse` tetap selaras dengan backend Rust.
 */
export function detectPlatformInBrowser(raw: string): PlatformDetectionResponse {
  const trimmed = raw.trim();
  if (!trimmed) {
    return {
      supported: false,
      parsed: null,
      errorCode: "empty_input",
      message: "Masukkan tautan video terlebih dahulu.",
    };
  }

  const url = parseHttpUrl(trimmed);
  if (!url) {
    return {
      supported: false,
      parsed: null,
      errorCode: "invalid_url",
      message:
        "Format tautan tidak valid. Pastikan Anda menempel URL HTTP/HTTPS yang benar.",
    };
  }

  const host = url.hostname.toLowerCase();
  const knownPlatform = detectKnownHost(host);
  if (!knownPlatform) {
    return {
      supported: false,
      parsed: null,
      errorCode: "unsupported_platform",
      message: `Domain '${host}' belum didukung. Simpan mendukung TikTok, YouTube, Instagram, Facebook, X, Pinterest, dan Threads.`,
    };
  }

  let parsed: ParsedPlatformUrl | null = null;
  switch (knownPlatform) {
    case "youtube":
      parsed = parseYouTube(url, trimmed);
      break;
    case "tiktok":
      parsed = parseTikTok(url, trimmed);
      break;
    case "instagram":
      parsed = parseInstagram(url, trimmed);
      break;
    case "threads":
      parsed = parseThreads(url, trimmed);
      break;
    case "facebook":
      parsed = parseFacebook(url, trimmed);
      break;
    case "x":
      parsed = parseX(url, trimmed);
      break;
    case "pinterest":
      parsed = parsePinterest(url, trimmed);
      break;
  }

  if (parsed) {
    return ok(parsed);
  }

  const displayName = PLATFORM_NAMES.get(knownPlatform) ?? knownPlatform;
  return {
    supported: false,
    parsed: null,
    errorCode: "unsupported_path",
    message: `Tautan ${displayName} ini tidak mengarah ke video/postingan publik yang dapat diunduh (misalnya halaman profil, pencarian, atau login).`,
  };
}

/**
 * Fallback parsing batch multi-baris di mode browser preview Vite agar selaras 1:1
 * dengan `parse_batch_urls` di backend Rust (skip baris kosong & komentar `#`, dedup URL ternormalisasi).
 */
export function detectBatchPlatformsInBrowser(
  rawText: string,
): BatchUrlParseReport {
  const valid: BatchParsedItem[] = [];
  const invalid: BatchInvalidItem[] = [];
  const seenNormalized = new Set<string>();
  let duplicateCount = 0;
  let totalNonEmptyLines = 0;

  const lines = rawText.split(/\r?\n/);
  lines.forEach((rawLine, index) => {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.startsWith("#")) {
      return;
    }

    totalNonEmptyLines += 1;
    const lineNumber = index + 1;
    const result = detectPlatformInBrowser(trimmed);

    if (result.supported && result.parsed) {
      if (seenNormalized.has(result.parsed.normalizedUrl)) {
        duplicateCount += 1;
      } else {
        seenNormalized.add(result.parsed.normalizedUrl);
        valid.push({
          lineNumber,
          parsed: result.parsed,
        });
      }
    } else {
      invalid.push({
        lineNumber,
        rawUrl: trimmed,
        errorCode: result.errorCode ?? "invalid_url",
        message:
          result.message ??
          "Format tautan tidak valid atau belum didukung oleh Simpan.",
      });
    }
  });

  return {
    valid,
    invalid,
    duplicateCount,
    totalNonEmptyLines,
  };
}
