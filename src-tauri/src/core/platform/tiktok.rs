use crate::core::models::{MediaKind, Platform};
use crate::core::platform::{host_matches, parse_http_url, path_segments, ParsedPlatformUrl};

const MIN_CONTENT_ID_LEN: usize = 5;
const MAX_CONTENT_ID_LEN: usize = 32;
const MIN_SHORT_CODE_LEN: usize = 4;
const MAX_SHORT_CODE_LEN: usize = 32;

/// Mem-parsing dan menormalisasi URL publik TikTok:
/// - `tiktok.com/@<user>/video/<id>` (termasuk `www.` dan `m.`)
/// - `tiktok.com/@<user>/photo/<id>` (slideshow -> `MediaKind::Carousel`)
/// - `m.tiktok.com/v/<id>.html`
/// - Short link (`is_short_link: true`): `vm.tiktok.com/<code>`, `vt.tiktok.com/<code>`,
///   dan `tiktok.com/t/<code>`
///
/// Seluruh parameter query pelacakan (`is_from_webapp`, `sender_device`, `_r`, dll.)
/// dibersihkan pada `normalized_url`. Domain tiruan dan halaman non-konten (seperti
/// halaman profil `@user`) ditolak.
pub fn parse_tiktok_url(raw: &str) -> Option<ParsedPlatformUrl> {
    let url = parse_http_url(raw)?;
    let host = url.host_str()?;

    if !host_matches(host, "tiktok.com") {
        return None;
    }

    let normalized_host = host.trim_end_matches('.').to_ascii_lowercase();
    let original_url = raw.trim().to_string();
    let segments = path_segments(&url);

    // 1. Subdomain short-link: vm.tiktok.com/<code> atau vt.tiktok.com/<code>
    if matches!(normalized_host.as_str(), "vm.tiktok.com" | "vt.tiktok.com") {
        if segments.len() != 1 {
            return None;
        }
        let code = segments[0];
        if !is_valid_short_code(code) {
            return None;
        }

        return Some(ParsedPlatformUrl {
            platform: Platform::TikTok,
            original_url,
            normalized_url: format!("https://{normalized_host}/{code}"),
            content_id: Some(code.to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: true,
            has_playlist: false,
            playlist_id: None,
        });
    }

    // Hanya terima host web/mobile TikTok utama untuk pola path konten.
    if !matches!(
        normalized_host.as_str(),
        "tiktok.com" | "www.tiktok.com" | "m.tiktok.com"
    ) {
        return None;
    }

    match segments.as_slice() {
        // 2. Short-link berbasis path: tiktok.com/t/<code>
        ["t", code] if is_valid_short_code(code) => Some(ParsedPlatformUrl {
            platform: Platform::TikTok,
            original_url,
            normalized_url: format!("https://www.tiktok.com/t/{code}"),
            content_id: Some((*code).to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: true,
            has_playlist: false,
            playlist_id: None,
        }),

        // 3. Video standar: tiktok.com/@<user>/video/<id>
        [user, "video", id] if is_valid_tiktok_handle(user) && is_valid_numeric_id(id) => {
            Some(ParsedPlatformUrl {
                platform: Platform::TikTok,
                original_url,
                normalized_url: format!("https://www.tiktok.com/{user}/video/{id}"),
                content_id: Some((*id).to_string()),
                kind_hint: MediaKind::Video,
                is_short_link: false,
                has_playlist: false,
                playlist_id: None,
            })
        }

        // 4. Photo slideshow: tiktok.com/@<user>/photo/<id>
        [user, "photo", id] if is_valid_tiktok_handle(user) && is_valid_numeric_id(id) => {
            Some(ParsedPlatformUrl {
                platform: Platform::TikTok,
                original_url,
                normalized_url: format!("https://www.tiktok.com/{user}/photo/{id}"),
                content_id: Some((*id).to_string()),
                kind_hint: MediaKind::Carousel,
                is_short_link: false,
                has_playlist: false,
                playlist_id: None,
            })
        }

        // 5. Format mobile lawas: m.tiktok.com/v/<id>.html
        ["v", id_segment] if normalized_host == "m.tiktok.com" => {
            let id = strip_html_suffix(id_segment)?;
            if !is_valid_numeric_id(id) {
                return None;
            }

            Some(ParsedPlatformUrl {
                platform: Platform::TikTok,
                original_url,
                normalized_url: format!("https://m.tiktok.com/v/{id}.html"),
                content_id: Some(id.to_string()),
                kind_hint: MediaKind::Video,
                is_short_link: false,
                has_playlist: false,
                playlist_id: None,
            })
        }

        _ => None,
    }
}

fn strip_html_suffix(segment: &str) -> Option<&str> {
    if let Some(stripped) = segment
        .strip_suffix(".html")
        .or_else(|| segment.strip_suffix(".HTML"))
    {
        Some(stripped)
    } else if !segment.contains('.') {
        Some(segment)
    } else {
        None
    }
}

fn is_valid_tiktok_handle(segment: &str) -> bool {
    let Some(username) = segment.strip_prefix('@') else {
        return false;
    };

    !username.is_empty()
        && username.len() <= 64
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-')
        && username.bytes().any(|b| b.is_ascii_alphanumeric())
}

fn is_valid_numeric_id(candidate: &str) -> bool {
    candidate.len() >= MIN_CONTENT_ID_LEN
        && candidate.len() <= MAX_CONTENT_ID_LEN
        && candidate.bytes().all(|b| b.is_ascii_digit())
}

fn is_valid_short_code(candidate: &str) -> bool {
    candidate.len() >= MIN_SHORT_CODE_LEN
        && candidate.len() <= MAX_SHORT_CODE_LEN
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_video_urls_and_strips_tracking_queries() {
        let parsed = parse_tiktok_url(
            "https://www.tiktok.com/@scout2015/video/6718335390845095173?is_from_webapp=1&sender_device=pc&_r=1",
        )
        .expect("should parse standard TikTok video URL");

        assert_eq!(parsed.platform, Platform::TikTok);
        assert_eq!(parsed.content_id.as_deref(), Some("6718335390845095173"));
        assert_eq!(
            parsed.normalized_url,
            "https://www.tiktok.com/@scout2015/video/6718335390845095173"
        );
        assert_eq!(parsed.kind_hint, MediaKind::Video);
        assert!(!parsed.is_short_link);
        assert!(!parsed.has_playlist);
        assert_eq!(parsed.playlist_id, None);

        let apex = parse_tiktok_url("tiktok.com/@creator.name_01/video/7345678901234567890/")
            .expect("should parse bare apex TikTok video URL");
        assert_eq!(
            apex.normalized_url,
            "https://www.tiktok.com/@creator.name_01/video/7345678901234567890"
        );
        assert!(!apex.is_short_link);

        let mobile = parse_tiktok_url(
            "https://m.tiktok.com/@demo_user/video/7345678901234567890?lang=id-ID",
        )
        .expect("should parse mobile subdomain TikTok video URL");
        assert_eq!(
            mobile.normalized_url,
            "https://www.tiktok.com/@demo_user/video/7345678901234567890"
        );
        assert_eq!(mobile.kind_hint, MediaKind::Video);
    }

    #[test]
    fn parses_photo_slideshow_as_carousel() {
        let parsed = parse_tiktok_url(
            "https://www.tiktok.com/@visual.creator/photo/7399123456789012345?is_from_webapp=1&_r=1",
        )
        .expect("should parse TikTok photo slideshow URL");

        assert_eq!(parsed.platform, Platform::TikTok);
        assert_eq!(parsed.content_id.as_deref(), Some("7399123456789012345"));
        assert_eq!(
            parsed.normalized_url,
            "https://www.tiktok.com/@visual.creator/photo/7399123456789012345"
        );
        assert_eq!(parsed.kind_hint, MediaKind::Carousel);
        assert!(!parsed.is_short_link);
    }

    #[test]
    fn parses_mobile_v_html_video_url() {
        let parsed = parse_tiktok_url(
            "https://m.tiktok.com/v/6718335390845095173.html?_d=secCgYIASAHKAESMgow&u_code=abc&_r=1",
        )
        .expect("should parse m.tiktok.com/v/<id>.html");

        assert_eq!(parsed.platform, Platform::TikTok);
        assert_eq!(parsed.content_id.as_deref(), Some("6718335390845095173"));
        assert_eq!(
            parsed.normalized_url,
            "https://m.tiktok.com/v/6718335390845095173.html"
        );
        assert_eq!(parsed.kind_hint, MediaKind::Video);
        assert!(!parsed.is_short_link);
    }

    #[test]
    fn parses_vm_vt_and_path_t_short_links() {
        let vm = parse_tiktok_url("https://vm.tiktok.com/ZM8abc123/?_r=1&sender_device=mobile")
            .expect("should parse vm.tiktok.com short link");
        assert_eq!(vm.platform, Platform::TikTok);
        assert!(vm.is_short_link);
        assert_eq!(vm.content_id.as_deref(), Some("ZM8abc123"));
        assert_eq!(vm.normalized_url, "https://vm.tiktok.com/ZM8abc123");
        assert_eq!(vm.kind_hint, MediaKind::Video);

        let vt = parse_tiktok_url("vt.tiktok.com/ZS2xyz789/")
            .expect("should parse bare vt.tiktok.com short link");
        assert!(vt.is_short_link);
        assert_eq!(vt.content_id.as_deref(), Some("ZS2xyz789"));
        assert_eq!(vt.normalized_url, "https://vt.tiktok.com/ZS2xyz789");

        let path_t = parse_tiktok_url(
            "https://www.tiktok.com/t/ZTR1a2B3c/?is_from_webapp=1&sender_device=pc",
        )
        .expect("should parse tiktok.com/t/<code> short link");
        assert!(path_t.is_short_link);
        assert_eq!(path_t.content_id.as_deref(), Some("ZTR1a2B3c"));
        assert_eq!(path_t.normalized_url, "https://www.tiktok.com/t/ZTR1a2B3c");

        let apex_t = parse_tiktok_url("https://tiktok.com/t/ZT8xyz987")
            .expect("should parse apex tiktok.com/t/<code>");
        assert!(apex_t.is_short_link);
        assert_eq!(apex_t.normalized_url, "https://www.tiktok.com/t/ZT8xyz987");
    }

    #[test]
    fn rejects_lookalike_domains_and_unsupported_subdomains() {
        assert!(parse_tiktok_url("https://nottiktok.com/@user/video/6718335390845095173").is_none());
        assert!(
            parse_tiktok_url("https://tiktok.com.evil.test/@user/video/6718335390845095173")
                .is_none()
        );
        assert!(
            parse_tiktok_url("https://shop.tiktok.com/@user/video/6718335390845095173").is_none()
        );
        assert!(parse_tiktok_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_none());
    }

    #[test]
    fn rejects_profile_non_content_and_malformed_paths() {
        // Halaman profil & direktori non-konten
        assert!(parse_tiktok_url("https://www.tiktok.com/@scout2015").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@scout2015/live").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/foryou").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/explore").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/tag/rust").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/music/sound-123456789").is_none());

        // Format handle, ID, atau short code tidak valid
        assert!(parse_tiktok_url("https://www.tiktok.com/scout2015/video/6718335390845095173").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@/video/6718335390845095173").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@.../video/6718335390845095173").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@user/video/not-digits").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@user/video/123").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@user/photo/abc").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@user/video/6718335390845095173/extra").is_none());
        assert!(parse_tiktok_url("https://m.tiktok.com/v/invalid.html").is_none());
        assert!(parse_tiktok_url("https://m.tiktok.com/v/6718335390845095173.php").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/v/6718335390845095173.html").is_none());
        assert!(parse_tiktok_url("https://vm.tiktok.com/").is_none());
        assert!(parse_tiktok_url("https://vm.tiktok.com/ab").is_none());
        assert!(parse_tiktok_url("https://vm.tiktok.com/ZM8abc123/extra").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/t/").is_none());
    }
}
