use crate::core::models::{MediaKind, Platform};
use crate::core::platform::{host_matches, parse_http_url, path_segments, ParsedPlatformUrl};

const RESERVED_PREFIXES: [&str; 9] = [
    "accounts",
    "about",
    "developer",
    "direct",
    "explore",
    "legal",
    "reels",
    "stories",
    "web",
];

/// Mem-parsing dan menormalisasi URL konten publik Instagram:
/// - `instagram.com/reel/<shortcode>` dan `/reels/<shortcode>`
/// - `instagram.com/p/<shortcode>` (post/carousel)
/// - `instagram.com/tv/<shortcode>`
/// - `instagram.com/<username>/reel/<shortcode>`, `/p/<shortcode>`, `/tv/<shortcode>`
/// - Short/share links: `instagram.com/share/<code...>`, `instagr.am/p/<shortcode>`
///
/// Catatan: Tautan non-konten publik (profil, explore, direct, accounts, stories yang
/// umumnya memerlukan login) ditolak secara eksplisit.
pub fn parse_instagram_url(raw: &str) -> Option<ParsedPlatformUrl> {
    let url = parse_http_url(raw)?;
    let host = url.host_str()?;

    let is_short_domain = host_matches(host, "instagr.am");
    let is_main_domain = host_matches(host, "instagram.com");

    if !is_short_domain && !is_main_domain {
        return None;
    }

    let original_url = raw.trim().to_string();
    let segments = path_segments(&url);
    if segments.len() < 2 {
        return None;
    }

    match segments.as_slice() {
        ["reel" | "reels", code, ..] if is_valid_shortcode(code) => Some(build_result(
            original_url,
            format!("https://www.instagram.com/reel/{code}/"),
            (*code).to_string(),
            MediaKind::Video,
            is_short_domain,
        )),
        ["p", code, ..] if is_valid_shortcode(code) => Some(build_result(
            original_url,
            format!("https://www.instagram.com/p/{code}/"),
            (*code).to_string(),
            MediaKind::Carousel,
            is_short_domain,
        )),
        ["tv", code, ..] if is_valid_shortcode(code) => Some(build_result(
            original_url,
            format!("https://www.instagram.com/tv/{code}/"),
            (*code).to_string(),
            MediaKind::Video,
            is_short_domain,
        )),
        ["share", "reel", code, ..] if is_valid_share_code(code) => Some(build_result(
            original_url,
            format!("https://www.instagram.com/share/reel/{code}/"),
            (*code).to_string(),
            MediaKind::Video,
            true,
        )),
        ["share", "p", code, ..] if is_valid_share_code(code) => Some(build_result(
            original_url,
            format!("https://www.instagram.com/share/p/{code}/"),
            (*code).to_string(),
            MediaKind::Carousel,
            true,
        )),
        ["share", "tv", code, ..] if is_valid_share_code(code) => Some(build_result(
            original_url,
            format!("https://www.instagram.com/share/tv/{code}/"),
            (*code).to_string(),
            MediaKind::Video,
            true,
        )),
        ["share", code] if is_valid_share_code(code) && *code != "reel" && *code != "p" => {
            Some(build_result(
                original_url,
                format!("https://www.instagram.com/share/{code}/"),
                (*code).to_string(),
                MediaKind::Video,
                true,
            ))
        }
        [username, kind @ ("reel" | "reels" | "p" | "tv"), code, ..]
            if is_valid_username(username) && is_valid_shortcode(code) =>
        {
            let (canonical_segment, media_kind) = match *kind {
                "p" => ("p", MediaKind::Carousel),
                "tv" => ("tv", MediaKind::Video),
                _ => ("reel", MediaKind::Video),
            };

            Some(build_result(
                original_url,
                format!("https://www.instagram.com/{canonical_segment}/{code}/"),
                (*code).to_string(),
                media_kind,
                is_short_domain,
            ))
        }
        _ => None,
    }
}

fn build_result(
    original_url: String,
    normalized_url: String,
    content_id: String,
    kind_hint: MediaKind,
    is_short_link: bool,
) -> ParsedPlatformUrl {
    ParsedPlatformUrl {
        platform: Platform::Instagram,
        original_url,
        normalized_url,
        content_id: Some(content_id),
        kind_hint,
        is_short_link,
        has_playlist: false,
        playlist_id: None,
    }
}

fn is_valid_shortcode(candidate: &str) -> bool {
    (5..=64).contains(&candidate.len())
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_valid_share_code(candidate: &str) -> bool {
    (4..=64).contains(&candidate.len())
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_valid_username(candidate: &str) -> bool {
    if candidate.is_empty() || candidate.len() > 30 {
        return false;
    }
    let lower = candidate.to_ascii_lowercase();
    if RESERVED_PREFIXES.contains(&lower.as_str()) {
        return false;
    }
    candidate
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reels_and_strips_tracking_query_params() {
        let parsed = parse_instagram_url(
            "https://www.instagram.com/reel/C8xYz12AbCd/?igsh=MWx5dGVzdA==&utm_source=ig_web_copy_link",
        )
        .expect("should parse Instagram reel");

        assert_eq!(parsed.platform, Platform::Instagram);
        assert_eq!(parsed.content_id.as_deref(), Some("C8xYz12AbCd"));
        assert_eq!(parsed.kind_hint, MediaKind::Video);
        assert!(!parsed.is_short_link);
        assert_eq!(
            parsed.normalized_url,
            "https://www.instagram.com/reel/C8xYz12AbCd/"
        );

        let plural = parse_instagram_url("https://m.instagram.com/reels/C8xYz12AbCd/")
            .expect("should parse plural /reels/");
        assert_eq!(
            plural.normalized_url,
            "https://www.instagram.com/reel/C8xYz12AbCd/"
        );
    }

    #[test]
    fn parses_posts_igtv_and_username_prefixed_links() {
        let post = parse_instagram_url("https://www.instagram.com/p/Cx9AbC12345/?img_index=2")
            .expect("should parse post/carousel");
        assert_eq!(post.kind_hint, MediaKind::Carousel);
        assert_eq!(
            post.normalized_url,
            "https://www.instagram.com/p/Cx9AbC12345/"
        );

        let with_user =
            parse_instagram_url("https://www.instagram.com/doaibu.dev/reel/C9ReelCode1/")
                .expect("should parse username-prefixed reel");
        assert_eq!(with_user.content_id.as_deref(), Some("C9ReelCode1"));
        assert_eq!(
            with_user.normalized_url,
            "https://www.instagram.com/reel/C9ReelCode1/"
        );

        let tv = parse_instagram_url("instagram.com/tv/B9TvCode123/")
            .expect("should parse bare-scheme IGTV link");
        assert_eq!(tv.kind_hint, MediaKind::Video);
        assert_eq!(
            tv.normalized_url,
            "https://www.instagram.com/tv/B9TvCode123/"
        );
    }

    #[test]
    fn parses_share_links_and_instagr_am_short_domain() {
        let share_reel = parse_instagram_url("https://www.instagram.com/share/reel/BAJm9XyZ12")
            .expect("should parse share/reel link");
        assert!(share_reel.is_short_link);
        assert_eq!(share_reel.kind_hint, MediaKind::Video);
        assert_eq!(
            share_reel.normalized_url,
            "https://www.instagram.com/share/reel/BAJm9XyZ12/"
        );

        let share_generic = parse_instagram_url("https://instagram.com/share/BAJm9XyZ12?igsh=abc")
            .expect("should parse generic share link");
        assert!(share_generic.is_short_link);
        assert_eq!(
            share_generic.normalized_url,
            "https://www.instagram.com/share/BAJm9XyZ12/"
        );

        let short_host = parse_instagram_url("https://instagr.am/p/Cx9AbC12345/")
            .expect("should parse instagr.am short host");
        assert!(short_host.is_short_link);
        assert_eq!(short_host.kind_hint, MediaKind::Carousel);
    }

    #[test]
    fn rejects_non_public_non_content_and_lookalike_domains() {
        assert!(parse_instagram_url("https://www.instagram.com/doaibu/").is_none());
        assert!(parse_instagram_url("https://www.instagram.com/explore/").is_none());
        assert!(parse_instagram_url("https://www.instagram.com/accounts/login/").is_none());
        assert!(
            parse_instagram_url("https://www.instagram.com/stories/doaibu/123456789/").is_none()
        );
        assert!(parse_instagram_url("https://www.instagram.com/reel/ab/").is_none());
        assert!(parse_instagram_url("https://notinstagram.com/reel/C8xYz12AbCd/").is_none());
        assert!(parse_instagram_url("https://instagram.com.evil.test/p/Cx9AbC12345/").is_none());
    }
}
