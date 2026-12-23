use crate::core::models::{MediaKind, Platform};
use crate::core::platform::{host_matches, parse_http_url, path_segments, ParsedPlatformUrl};

const MIN_STATUS_ID_LEN: usize = 5;
const MAX_STATUS_ID_LEN: usize = 25;

const RESERVED_USER_SEGMENTS: [&str; 15] = [
    "compose",
    "explore",
    "hashtag",
    "home",
    "i",
    "intent",
    "login",
    "logout",
    "messages",
    "notifications",
    "privacy",
    "search",
    "settings",
    "signup",
    "tos",
];

/// Mem-parsing dan menormalisasi URL status/post publik X (Twitter):
/// - `x.com/<user>/status/<id>` dan `twitter.com/<user>/status/<id>` (termasuk `www.`, `mobile.`)
/// - `x.com/<user>/statuses/<id>` dan `twitter.com/<user>/statuses/<id>`
/// - `x.com/i/status/<id>` dan `twitter.com/i/status/<id>`
/// - `x.com/i/web/status/<id>` dan `twitter.com/i/web/status/<id>`
///
/// Seluruh URL dinormalisasi ke `https://x.com/<user>/status/<id>` (atau
/// `https://x.com/i/status/<id>`), membersihkan parameter pelacakan (`s`, `t`, `ref_src`, dll.),
/// serta menolak domain tiruan, halaman profil/pencarian, dan ID status non-numerik.
pub fn parse_x_url(raw: &str) -> Option<ParsedPlatformUrl> {
    let url = parse_http_url(raw)?;
    let host = url.host_str()?;
    let normalized_host = host.trim_end_matches('.').to_ascii_lowercase();

    let is_x_host = host_matches(host, "x.com")
        && matches!(normalized_host.as_str(), "x.com" | "www.x.com" | "mobile.x.com");
    let is_twitter_host = host_matches(host, "twitter.com")
        && matches!(
            normalized_host.as_str(),
            "twitter.com" | "www.twitter.com" | "mobile.twitter.com"
        );

    if !is_x_host && !is_twitter_host {
        return None;
    }

    let original_url = raw.trim().to_string();
    let segments = path_segments(&url);

    match segments.as_slice() {
        // x.com/i/status/<id>[/video|photo/<n>]
        ["i", "status" | "statuses", id, rest @ ..]
            if is_valid_status_id(id) && is_valid_media_tail(rest) =>
        {
            Some(build_result(
                original_url,
                format!("https://x.com/i/status/{id}"),
                (*id).to_string(),
            ))
        }

        // x.com/i/web/status/<id>[/video|photo/<n>]
        ["i", "web", "status" | "statuses", id, rest @ ..]
            if is_valid_status_id(id) && is_valid_media_tail(rest) =>
        {
            Some(build_result(
                original_url,
                format!("https://x.com/i/status/{id}"),
                (*id).to_string(),
            ))
        }

        // x.com/<user>/status/<id>[/video|photo/<n>] atau /<user>/statuses/<id>
        [user, "status" | "statuses", id, rest @ ..]
            if is_valid_x_handle(user) && is_valid_status_id(id) && is_valid_media_tail(rest) =>
        {
            Some(build_result(
                original_url,
                format!("https://x.com/{user}/status/{id}"),
                (*id).to_string(),
            ))
        }

        _ => None,
    }
}

fn build_result(
    original_url: String,
    normalized_url: String,
    content_id: String,
) -> ParsedPlatformUrl {
    ParsedPlatformUrl {
        platform: Platform::X,
        original_url,
        normalized_url,
        content_id: Some(content_id),
        kind_hint: MediaKind::Video,
        is_short_link: false,
        has_playlist: false,
        playlist_id: None,
    }
}

fn is_valid_x_handle(candidate: &str) -> bool {
    if candidate.is_empty() || candidate.len() > 30 {
        return false;
    }

    let lower = candidate.to_ascii_lowercase();
    if RESERVED_USER_SEGMENTS.contains(&lower.as_str()) {
        return false;
    }

    candidate
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_valid_status_id(candidate: &str) -> bool {
    (MIN_STATUS_ID_LEN..=MAX_STATUS_ID_LEN).contains(&candidate.len())
        && candidate.bytes().all(|b| b.is_ascii_digit())
}

fn is_valid_media_tail(rest: &[&str]) -> bool {
    match rest {
        [] => true,
        ["video" | "photo", index] => {
            !index.is_empty() && index.len() <= 2 && index.bytes().all(|b| b.is_ascii_digit())
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_x_and_twitter_status_urls_and_normalizes_to_x_com() {
        let x_url = parse_x_url(
            "https://x.com/rustlang/status/1890123456789012345?s=46&t=abc123&ref_src=twsrc%5Etfw",
        )
        .expect("should parse x.com status URL");

        assert_eq!(x_url.platform, Platform::X);
        assert_eq!(x_url.content_id.as_deref(), Some("1890123456789012345"));
        assert_eq!(
            x_url.normalized_url,
            "https://x.com/rustlang/status/1890123456789012345"
        );
        assert_eq!(x_url.kind_hint, MediaKind::Video);
        assert!(!x_url.is_short_link);
        assert!(!x_url.has_playlist);
        assert_eq!(x_url.playlist_id, None);

        let twitter_url = parse_x_url(
            "https://www.twitter.com/NASA/status/1890123456789012345?s=20&t=trackme",
        )
        .expect("should parse www.twitter.com status URL");
        assert_eq!(
            twitter_url.normalized_url,
            "https://x.com/NASA/status/1890123456789012345"
        );

        let mobile_statuses = parse_x_url(
            "mobile.twitter.com/dev_user/statuses/1890123456789012345/video/1?s=19",
        )
        .expect("should parse bare mobile.twitter.com statuses URL with /video/1");
        assert_eq!(
            mobile_statuses.normalized_url,
            "https://x.com/dev_user/status/1890123456789012345"
        );
    }

    #[test]
    fn parses_i_status_and_i_web_status_urls() {
        let i_status = parse_x_url("https://x.com/i/status/1890123456789012345?s=20")
            .expect("should parse x.com/i/status/<id>");
        assert_eq!(i_status.content_id.as_deref(), Some("1890123456789012345"));
        assert_eq!(
            i_status.normalized_url,
            "https://x.com/i/status/1890123456789012345"
        );

        let i_web = parse_x_url(
            "https://mobile.x.com/i/web/status/1890123456789012345?ref_src=twsrc",
        )
        .expect("should parse mobile.x.com/i/web/status/<id>");
        assert_eq!(
            i_web.normalized_url,
            "https://x.com/i/status/1890123456789012345"
        );

        let twitter_i_web =
            parse_x_url("https://twitter.com/i/web/status/1890123456789012345/photo/1")
                .expect("should parse twitter.com/i/web/status/<id>/photo/1");
        assert_eq!(
            twitter_i_web.normalized_url,
            "https://x.com/i/status/1890123456789012345"
        );
    }

    #[test]
    fn rejects_lookalike_domains_profiles_search_and_non_numeric_ids() {
        // Domain tiruan & subdomain tidak sah
        assert!(parse_x_url("https://notx.com/rustlang/status/1890123456789012345").is_none());
        assert!(
            parse_x_url("https://x.com.evil.test/rustlang/status/1890123456789012345").is_none()
        );
        assert!(
            parse_x_url("https://nottwitter.com/rustlang/status/1890123456789012345").is_none()
        );
        assert!(
            parse_x_url("https://twitter.com.evil.test/rustlang/status/1890123456789012345")
                .is_none()
        );
        assert!(parse_x_url("https://api.x.com/rustlang/status/1890123456789012345").is_none());

        // Halaman profil, search, dan non-status
        assert!(parse_x_url("https://x.com/rustlang").is_none());
        assert!(parse_x_url("https://x.com/rustlang/media").is_none());
        assert!(parse_x_url("https://x.com/search?q=rust").is_none());
        assert!(parse_x_url("https://x.com/explore").is_none());
        assert!(parse_x_url("https://x.com/home").is_none());
        assert!(parse_x_url("https://x.com/i/flow/login").is_none());
        assert!(parse_x_url("https://x.com/search/status/1890123456789012345").is_none());

        // ID non-numerik, terlalu pendek, atau sub-path tidak valid
        assert!(parse_x_url("https://x.com/rustlang/status/notanumber").is_none());
        assert!(parse_x_url("https://x.com/rustlang/status/1890abc").is_none());
        assert!(parse_x_url("https://x.com/rustlang/status/123").is_none());
        assert!(parse_x_url("https://x.com/i/status/abc").is_none());
        assert!(parse_x_url("https://x.com/rustlang/status/").is_none());
        assert!(parse_x_url("https://x.com/rustlang/status/1890123456789012345/likes").is_none());
        assert!(parse_x_url("https://x.com/rustlang/status/1890123456789012345/video/abc").is_none());
    }
}
