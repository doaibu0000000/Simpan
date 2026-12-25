use simpan::core::models::{MediaKind, Platform};
use simpan::core::platform::{
    detect_platform_url, parse_batch_urls, parse_supported_url, PlatformDetectionError,
};

#[test]
fn parses_all_seven_platforms_canonical_short_and_tracking_stripped_urls() {
    let cases: &[(&str, Platform, &str, MediaKind, bool)] = &[
        // 1. YouTube
        (
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&si=abc123&pp=ygUIdGVzdA%3D%3D&t=42",
            Platform::YouTube,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            MediaKind::Video,
            false,
        ),
        (
            "youtu.be/dQw4w9WgXcQ?si=sharetoken",
            Platform::YouTube,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            MediaKind::Video,
            true,
        ),
        (
            "<https://m.youtube.com/shorts/aqz-KE-bpKQ?feature=share>",
            Platform::YouTube,
            "https://www.youtube.com/shorts/aqz-KE-bpKQ",
            MediaKind::Video,
            false,
        ),
        (
            "https://music.youtube.com/watch?v=jNQXAC9IVRw&list=PLSimpanTest123&index=2",
            Platform::YouTube,
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PLSimpanTest123",
            MediaKind::Video,
            false,
        ),
        (
            "https://www.youtube.com/playlist?list=PLSimpanTest123&si=xyz",
            Platform::YouTube,
            "https://www.youtube.com/playlist?list=PLSimpanTest123",
            MediaKind::Playlist,
            false,
        ),
        (
            "https://www.youtube.com/show/VLPLva4ce7I-goQ6jgMigDCjCrYIOyPn6SKQ?sbp=KgtrT3NFbEZrWnkxd0AB",
            Platform::YouTube,
            "https://www.youtube.com/playlist?list=PLva4ce7I-goQ6jgMigDCjCrYIOyPn6SKQ",
            MediaKind::Playlist,
            false,
        ),
        (
            "https://youtu.be/kOsElFkZy1w",
            Platform::YouTube,
            "https://www.youtube.com/watch?v=kOsElFkZy1w",
            MediaKind::Video,
            true,
        ),
        // 2. TikTok
        (
            "https://www.tiktok.com/@kreator.id/video/7345678901234567890?is_from_webapp=1&sender_device=pc",
            Platform::TikTok,
            "https://www.tiktok.com/@kreator.id/video/7345678901234567890",
            MediaKind::Video,
            false,
        ),
        (
            "https://www.tiktok.com/@kreator.id/photo/7345678901234567891?_r=1",
            Platform::TikTok,
            "https://www.tiktok.com/@kreator.id/photo/7345678901234567891",
            MediaKind::Carousel,
            false,
        ),
        (
            "https://vm.tiktok.com/ZM8AbCdEf/?k=1",
            Platform::TikTok,
            "https://vm.tiktok.com/ZM8AbCdEf",
            MediaKind::Video,
            true,
        ),
        (
            "https://vt.tiktok.com/ZSN123456/",
            Platform::TikTok,
            "https://vt.tiktok.com/ZSN123456",
            MediaKind::Video,
            true,
        ),
        // 3. Instagram
        (
            "https://www.instagram.com/reel/Cx9AbC12345/?igsh=MzRlODBiNWFlZA==",
            Platform::Instagram,
            "https://www.instagram.com/reel/Cx9AbC12345/",
            MediaKind::Video,
            false,
        ),
        (
            "https://instagram.com/p/Cy1XyZ98765/?utm_source=ig_web_copy_link",
            Platform::Instagram,
            "https://www.instagram.com/p/Cy1XyZ98765/",
            MediaKind::Carousel,
            false,
        ),
        (
            "https://instagr.am/reel/Cx9AbC12345/",
            Platform::Instagram,
            "https://www.instagram.com/reel/Cx9AbC12345/",
            MediaKind::Video,
            true,
        ),
        // 4. Threads
        (
            "https://www.threads.net/@simpan.app/post/C9AbCdEfGhI?xmt=AQGz123",
            Platform::Threads,
            "https://www.threads.com/@simpan.app/post/C9AbCdEfGhI",
            MediaKind::Video,
            false,
        ),
        (
            "https://threads.com/t/C9AbCdEfGhI/",
            Platform::Threads,
            "https://www.threads.com/t/C9AbCdEfGhI",
            MediaKind::Video,
            true,
        ),
        // 5. Facebook
        (
            "https://www.facebook.com/watch/?v=987654321098765&ref=sharing",
            Platform::Facebook,
            "https://www.facebook.com/watch/?v=987654321098765",
            MediaKind::Video,
            false,
        ),
        (
            "https://m.facebook.com/reel/987654321098765/?s=yWDuG2",
            Platform::Facebook,
            "https://www.facebook.com/reel/987654321098765",
            MediaKind::Video,
            false,
        ),
        (
            "https://fb.watch/s1MpAn2026/?mibextid=NnVzG8",
            Platform::Facebook,
            "https://fb.watch/s1MpAn2026",
            MediaKind::Video,
            true,
        ),
        (
            "https://www.facebook.com/share/r/1AbCdEf99/?mibextid=wwXIfr",
            Platform::Facebook,
            "https://www.facebook.com/share/r/1AbCdEf99",
            MediaKind::Video,
            true,
        ),
        // 6. X (Twitter)
        (
            "https://twitter.com/rustlang/status/1890123456789012345?s=20&t=abc",
            Platform::X,
            "https://x.com/rustlang/status/1890123456789012345",
            MediaKind::Video,
            false,
        ),
        (
            "https://mobile.x.com/i/web/status/1890123456789012345?s=46",
            Platform::X,
            "https://x.com/i/status/1890123456789012345",
            MediaKind::Video,
            false,
        ),
        // 7. Pinterest
        (
            "https://www.pinterest.com/pin/1234567890123456/?invite_code=abc",
            Platform::Pinterest,
            "https://www.pinterest.com/pin/1234567890123456/",
            MediaKind::Video,
            false,
        ),
        (
            "https://id.pinterest.com/pin/desain-ui-desktop--1234567890123456/",
            Platform::Pinterest,
            "https://www.pinterest.com/pin/1234567890123456/",
            MediaKind::Video,
            false,
        ),
        (
            "https://pin.it/6AbCdEf99?utm_medium=share",
            Platform::Pinterest,
            "https://pin.it/6AbCdEf99",
            MediaKind::Video,
            true,
        ),
    ];

    for (raw, expected_platform, expected_normalized, expected_kind, expected_short) in cases {
        let parsed = detect_platform_url(raw)
            .unwrap_or_else(|err| panic!("expected '{raw}' to parse cleanly, got {err:?}"));
        assert_eq!(
            parsed.platform, *expected_platform,
            "platform mismatch for {raw}"
        );
        assert_eq!(
            parsed.normalized_url, *expected_normalized,
            "normalized_url mismatch for {raw}"
        );
        assert_eq!(parsed.kind_hint, *expected_kind, "kind mismatch for {raw}");
        assert_eq!(
            parsed.is_short_link, *expected_short,
            "is_short_link mismatch for {raw}"
        );
        assert!(parse_supported_url(raw).is_some());
    }
}

#[test]
fn rejects_lookalike_domains_invalid_schemes_and_non_media_paths_across_all_platforms() {
    // Empty input
    assert_eq!(
        detect_platform_url(""),
        Err(PlatformDetectionError::EmptyInput)
    );
    assert_eq!(
        detect_platform_url("   \t\r\n "),
        Err(PlatformDetectionError::EmptyInput)
    );

    // Invalid URLs & non-HTTP schemes
    for invalid in [
        "bukan-url",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "ftp://youtube.com/watch?v=dQw4w9WgXcQ",
        "data:text/html,<h1>x</h1>",
        "https://youtube.com/watch?v=dQw4w9WgXcQ extra",
    ] {
        assert_eq!(
            detect_platform_url(invalid),
            Err(PlatformDetectionError::InvalidUrl),
            "expected InvalidUrl for '{invalid}'"
        );
    }

    // Lookalike / spoofed domains must be UnsupportedPlatform
    for lookalike in [
        "https://evil-youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtube.com.evil.test/watch?v=dQw4w9WgXcQ",
        "https://not-tiktok.com/@u/video/7345678901234567890",
        "https://faketiktok.com/@u/video/7345678901234567890",
        "https://myinstagram.com/reel/Cx9AbC12345/",
        "https://evilthreads.com/@u/post/C9AbCdEfGhI",
        "https://notfacebook.com/watch/?v=987654321098765",
        "https://fake-x.com/rustlang/status/1890123456789012345",
        "https://fakepin.it/6AbCdEf99",
    ] {
        assert!(
            matches!(
                detect_platform_url(lookalike),
                Err(PlatformDetectionError::UnsupportedPlatform { .. })
            ),
            "expected UnsupportedPlatform for '{lookalike}'"
        );
    }

    // Known platform hosts with non-media paths (login, profile, search, home) -> UnsupportedPath
    let unsupported_paths: &[(&str, Platform)] = &[
        (
            "https://www.youtube.com/results?search_query=rust",
            Platform::YouTube,
        ),
        ("https://www.youtube.com/@SimpanChannel", Platform::YouTube),
        ("https://www.tiktok.com/@kreator.id", Platform::TikTok),
        ("https://www.instagram.com/explore/", Platform::Instagram),
        (
            "https://www.instagram.com/accounts/login/",
            Platform::Instagram,
        ),
        ("https://www.threads.com/@simpan.app", Platform::Threads),
        ("https://www.facebook.com/login.php", Platform::Facebook),
        ("https://x.com/home", Platform::X),
        ("https://x.com/search?q=tauri", Platform::X),
        ("https://www.pinterest.com/ideas/", Platform::Pinterest),
    ];

    for (raw, expected_platform) in unsupported_paths {
        assert_eq!(
            detect_platform_url(raw),
            Err(PlatformDetectionError::UnsupportedPath {
                platform: *expected_platform
            }),
            "expected UnsupportedPath({expected_platform:?}) for '{raw}'"
        );
    }
}

#[test]
fn batch_parser_handles_all_seven_platforms_crlf_comments_and_alias_deduplication() {
    let raw_batch = concat!(
        "# Daftar unduhan lintas 7 platform\r\n",
        "\r\n",
        "https://youtu.be/dQw4w9WgXcQ?si=one\r\n",
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ&si=two\r\n",
        "https://www.tiktok.com/@simpan/video/7345678901234567890\r\n",
        "https://www.instagram.com/reel/Cx9AbC12345/\r\n",
        "https://www.threads.net/@simpan/post/C9AbCdEfGhI\r\n",
        "https://www.threads.com/@simpan/post/C9AbCdEfGhI?xmt=dup\r\n",
        "https://www.facebook.com/reel/987654321098765\r\n",
        "https://twitter.com/rustlang/status/1890123456789012345\r\n",
        "https://x.com/rustlang/status/1890123456789012345?s=20\r\n",
        "https://www.pinterest.com/pin/1234567890123456/\r\n",
        "https://example.org/unsupported\r\n",
        "   # komentar akhir\r\n"
    );

    let report = parse_batch_urls(raw_batch);
    assert_eq!(report.total_non_empty_lines, 11);
    assert_eq!(report.valid.len(), 7);
    assert_eq!(report.duplicate_count, 3);
    assert_eq!(report.invalid.len(), 1);
    assert_eq!(report.invalid[0].line_number, 13);
    assert_eq!(report.invalid[0].error_code, "unsupported_platform");

    let detected_platforms: Vec<Platform> =
        report.valid.iter().map(|i| i.parsed.platform).collect();
    assert_eq!(
        detected_platforms,
        vec![
            Platform::YouTube,
            Platform::TikTok,
            Platform::Instagram,
            Platform::Threads,
            Platform::Facebook,
            Platform::X,
            Platform::Pinterest,
        ]
    );
}

#[test]
fn platform_enum_covers_exactly_seven_unique_platforms_with_serde_roundtrip() {
    use std::collections::HashSet;

    assert_eq!(Platform::ALL.len(), 7);
    let mut seen_json = HashSet::new();
    for platform in Platform::ALL {
        assert!(!platform.display_name().is_empty());

        let json = serde_json::to_string(&platform).expect("serialize Platform");
        assert!(seen_json.insert(json.clone()), "duplicate JSON key {json}");
        let back: Platform = serde_json::from_str(&json).expect("deserialize Platform");
        assert_eq!(back, platform);
    }
    assert_eq!(seen_json.len(), 7);
}

#[test]
fn batch_parser_handles_comments_only_and_classifies_invalid_and_unsupported_path_errors() {
    let comments_only = "# baris komentar\r\n   \r\n\t# komentar kedua\n";
    let empty_report = parse_batch_urls(comments_only);
    assert_eq!(empty_report.total_non_empty_lines, 0);
    assert!(empty_report.valid.is_empty());
    assert!(empty_report.invalid.is_empty());
    assert_eq!(empty_report.duplicate_count, 0);

    let mixed_errors = concat!(
        "# Cek klasifikasi error per baris\n",
        "bukan-tautan-valid\n",
        "https://www.instagram.com/explore/\n",
        "https://x.com/home\n",
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ\n"
    );
    let report = parse_batch_urls(mixed_errors);
    assert_eq!(report.total_non_empty_lines, 4);
    assert_eq!(report.valid.len(), 1);
    assert_eq!(report.invalid.len(), 3);

    assert_eq!(report.invalid[0].line_number, 2);
    assert_eq!(report.invalid[0].error_code, "invalid_url");
    assert_eq!(report.invalid[1].line_number, 3);
    assert_eq!(report.invalid[1].error_code, "unsupported_path");
    assert_eq!(report.invalid[2].line_number, 4);
    assert_eq!(report.invalid[2].error_code, "unsupported_path");
}
