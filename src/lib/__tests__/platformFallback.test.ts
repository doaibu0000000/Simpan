import { describe, expect, it } from "vitest";
import { extractCandidateClipboardUrl } from "../../hooks/useClipboardWatcher";
import {
  detectBatchPlatformsInBrowser,
  detectPlatformInBrowser,
} from "../platformFallback";
import type { Platform } from "../../types";

describe("detectPlatformInBrowser", () => {
  it("mendeteksi seluruh 7 platform publik beserta normalisasi URL & penanda khusus", () => {
    const cases: Array<{
      raw: string;
      platform: Platform;
      normalizedUrl: string;
      isShortLink?: boolean;
      hasPlaylist?: boolean;
      kindHint?: string;
    }> = [
      {
        raw: "https://youtu.be/dQw4w9WgXcQ?si=track123",
        platform: "youtube",
        normalizedUrl: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        isShortLink: true,
      },
      {
        raw: "https://www.youtube.com/playlist?list=PLSimpanDemo2026",
        platform: "youtube",
        normalizedUrl: "https://www.youtube.com/playlist?list=PLSimpanDemo2026",
        hasPlaylist: true,
        kindHint: "playlist",
      },
      {
        raw: "https://www.tiktok.com/@kreator.id/video/7345678901234567890?is_from_webapp=1",
        platform: "tiktok",
        normalizedUrl:
          "https://www.tiktok.com/@kreator.id/video/7345678901234567890",
      },
      {
        raw: "https://vm.tiktok.com/ZM6abc123",
        platform: "tiktok",
        normalizedUrl: "https://vm.tiktok.com/ZM6abc123",
        isShortLink: true,
      },
      {
        raw: "https://www.instagram.com/p/Cx9AbC12345/?igsh=xyz",
        platform: "instagram",
        normalizedUrl: "https://www.instagram.com/p/Cx9AbC12345/",
        kindHint: "carousel",
      },
      {
        raw: "https://fb.watch/ab12CD34ef/",
        platform: "facebook",
        normalizedUrl: "https://fb.watch/ab12CD34ef",
        isShortLink: true,
      },
      {
        raw: "https://twitter.com/rustlang/status/1890123456789012345?s=20&t=abc",
        platform: "x",
        normalizedUrl: "https://x.com/rustlang/status/1890123456789012345",
      },
      {
        raw: "https://pin.it/4aBcDeF",
        platform: "pinterest",
        normalizedUrl: "https://pin.it/4aBcDeF",
        isShortLink: true,
      },
      {
        raw: "https://www.threads.net/@simpan/post/CuX_uyAB012?xmt=AQF",
        platform: "threads",
        normalizedUrl: "https://www.threads.com/@simpan/post/CuX_uyAB012",
      },
    ];

    for (const tc of cases) {
      const res = detectPlatformInBrowser(tc.raw);
      expect(res.supported, `expected valid for ${tc.raw}`).toBe(true);
      expect(res.parsed?.platform).toBe(tc.platform);
      expect(res.parsed?.normalizedUrl).toBe(tc.normalizedUrl);
      if (tc.isShortLink !== undefined) {
        expect(res.parsed?.isShortLink).toBe(tc.isShortLink);
      }
      if (tc.hasPlaylist !== undefined) {
        expect(res.parsed?.hasPlaylist).toBe(tc.hasPlaylist);
      }
      if (tc.kindHint !== undefined) {
        expect(res.parsed?.kindHint).toBe(tc.kindHint);
      }
    }
  });

  it("menolak domain tiruan, skema non-HTTP, input kosong, dan path non-media", () => {
    expect(detectPlatformInBrowser("   ").errorCode).toBe("empty_input");

    for (const badUrl of [
      "bukan-tautan",
      "javascript:alert(1)",
      "file:///etc/passwd",
      "ftp://youtube.com/watch?v=dQw4w9WgXcQ",
    ]) {
      const res = detectPlatformInBrowser(badUrl);
      expect(res.supported).toBe(false);
      expect(res.errorCode).toBe("invalid_url");
    }

    for (const lookalike of [
      "https://evil-youtube.com/watch?v=dQw4w9WgXcQ",
      "https://faketiktok.com/@user/video/7345678901234567890",
      "https://notfacebook.com/reel/987654321098765",
      "https://fake-x.com/rustlang/status/1890123456789012345",
      "https://fakepin.it/4aBcDeF",
    ]) {
      const res = detectPlatformInBrowser(lookalike);
      expect(res.supported).toBe(false);
      expect(res.errorCode).toBe("unsupported_platform");
    }

    for (const nonMedia of [
      "https://www.youtube.com/results?search_query=tauri",
      "https://www.instagram.com/explore/",
      "https://x.com/home",
      "https://www.facebook.com/login.php",
    ]) {
      const res = detectPlatformInBrowser(nonMedia);
      expect(res.supported).toBe(false);
      expect(res.errorCode).toBe("unsupported_path");
    }
  });
});

describe("detectBatchPlatformsInBrowser", () => {
  it("melewati komentar/baris kosong, mendeduplikasi alias, dan melaporkan baris gagal", () => {
    const rawBatch = [
      "# Daftar unduhan publik",
      "",
      "https://youtu.be/dQw4w9WgXcQ?si=1",
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ&si=2",
      "https://twitter.com/rustlang/status/1890123456789012345",
      "https://x.com/rustlang/status/1890123456789012345?s=20",
      "https://www.instagram.com/explore/",
      "https://example.org/video/123",
    ].join("\r\n");

    const report = detectBatchPlatformsInBrowser(rawBatch);
    expect(report.totalNonEmptyLines).toBe(6);
    expect(report.valid).toHaveLength(2);
    expect(report.duplicateCount).toBe(2);
    expect(report.invalid).toHaveLength(2);
    expect(report.invalid[0]).toMatchObject({
      lineNumber: 7,
      errorCode: "unsupported_path",
    });
    expect(report.invalid[1]).toMatchObject({
      lineNumber: 8,
      errorCode: "unsupported_platform",
    });
  });
});

describe("extractCandidateClipboardUrl", () => {
  it("mengekstrak URL langsung, teks share-sheet, prefix URL:, serta membersihkan karakter zero-width", () => {
    expect(
      extractCandidateClipboardUrl(
        "\u200BURL: https://vt.tiktok.com/ZM6abc123/\uFEFF",
      ),
    ).toBe("https://vt.tiktok.com/ZM6abc123/");

    expect(
      extractCandidateClipboardUrl(
        "Lihat video publik ini https://youtu.be/dQw4w9WgXcQ!",
      ),
    ).toBe("https://youtu.be/dQw4w9WgXcQ");

    expect(
      extractCandidateClipboardUrl("<https://x.com/rustlang/status/1890123456789012345>."),
    ).toBe("https://x.com/rustlang/status/1890123456789012345");
  });

  it("mengabaikan teks kosong, multi-baris, atau teks yang melebihi batas panjang", () => {
    expect(extractCandidateClipboardUrl("   ")).toBeNull();
    expect(
      extractCandidateClipboardUrl(
        "https://youtu.be/dQw4w9WgXcQ\nhttps://vm.tiktok.com/ZM6abc123",
      ),
    ).toBeNull();
    expect(extractCandidateClipboardUrl("a".repeat(2050))).toBeNull();
    expect(extractCandidateClipboardUrl("hanya teks biasa tanpa url")).toBeNull();
  });
});
