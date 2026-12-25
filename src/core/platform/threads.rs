use crate::core::models::{MediaKind, Platform};
use crate::core::platform::{host_matches, parse_http_url, path_segments, ParsedPlatformUrl};

/// Mem-parsing dan menormalisasi URL konten publik Threads (`threads.net` & `threads.com`):
/// - `threads.net/@<username>/post/<shortcode>`
/// - `threads.com/@<username>/post/<shortcode>`
/// - `threads.net/t/<shortcode>` dan `threads.com/t/<shortcode>` (short link)
/// - `threads.net/post/<shortcode>` dan `threads.com/post/<shortcode>`
pub fn parse_threads_url(raw: &str) -> Option<ParsedPlatformUrl> {
    let url = parse_http_url(raw)?;
    let host = url.host_str()?;

    if !host_matches(host, "threads.net") && !host_matches(host, "threads.com") {
        return None;
    }

    let original_url = raw.trim().to_string();
    let segments = path_segments(&url);

    match segments.as_slice() {
        [user_segment, "post", code, ..]
            if is_valid_at_username(user_segment) && is_valid_post_code(code) =>
        {
            Some(ParsedPlatformUrl {
                platform: Platform::Threads,
                original_url,
                normalized_url: format!("https://www.threads.com/{user_segment}/post/{code}"),
                content_id: Some((*code).to_string()),
                kind_hint: MediaKind::Video,
                is_short_link: false,
                has_playlist: false,
                playlist_id: None,
            })
        }
        ["t", code, ..] if is_valid_post_code(code) => Some(ParsedPlatformUrl {
            platform: Platform::Threads,
            original_url,
            normalized_url: format!("https://www.threads.com/t/{code}"),
            content_id: Some((*code).to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: true,
            has_playlist: false,
            playlist_id: None,
        }),
        ["post", code, ..] if is_valid_post_code(code) => Some(ParsedPlatformUrl {
            platform: Platform::Threads,
            original_url,
            normalized_url: format!("https://www.threads.com/post/{code}"),
            content_id: Some((*code).to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: false,
            has_playlist: false,
            playlist_id: None,
        }),
        _ => None,
    }
}

fn is_valid_at_username(segment: &str) -> bool {
    let Some(username) = segment.strip_prefix('@') else {
        return false;
    };

    !username.is_empty()
        && username.len() <= 30
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

fn is_valid_post_code(candidate: &str) -> bool {
    (5..=64).contains(&candidate.len())
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_threads_net_and_threads_com_post_urls() {
        let from_net =
            parse_threads_url("https://www.threads.net/@zuck/post/CuX_uyAB012?xmt=AQGz123&slof=1")
                .expect("should parse threads.net post URL");

        assert_eq!(from_net.platform, Platform::Threads);
        assert_eq!(from_net.content_id.as_deref(), Some("CuX_uyAB012"));
        assert_eq!(from_net.kind_hint, MediaKind::Video);
        assert!(!from_net.is_short_link);
        assert_eq!(
            from_net.normalized_url,
            "https://www.threads.com/@zuck/post/CuX_uyAB012"
        );

        let from_com = parse_threads_url("threads.com/@doaibu.dev/post/DA123456789/media")
            .expect("should parse bare-scheme threads.com post URL");
        assert_eq!(from_com.content_id.as_deref(), Some("DA123456789"));
        assert_eq!(
            from_com.normalized_url,
            "https://www.threads.com/@doaibu.dev/post/DA123456789"
        );
    }

    #[test]
    fn parses_short_and_direct_post_links() {
        let short = parse_threads_url("https://www.threads.net/t/CuX_uyAB012/?xmt=abc")
            .expect("should parse /t/ short link");
        assert!(short.is_short_link);
        assert_eq!(short.content_id.as_deref(), Some("CuX_uyAB012"));
        assert_eq!(
            short.normalized_url,
            "https://www.threads.com/t/CuX_uyAB012"
        );

        let direct = parse_threads_url("https://threads.com/post/CuX_uyAB012")
            .expect("should parse /post/ link");
        assert!(!direct.is_short_link);
        assert_eq!(
            direct.normalized_url,
            "https://www.threads.com/post/CuX_uyAB012"
        );
    }

    #[test]
    fn rejects_profiles_non_content_and_lookalike_domains() {
        assert!(parse_threads_url("https://www.threads.net/@zuck").is_none());
        assert!(parse_threads_url("https://www.threads.com/search?q=rust").is_none());
        assert!(parse_threads_url("https://www.threads.com/activity").is_none());
        assert!(parse_threads_url("https://www.threads.com/zuck/post/CuX_uyAB012").is_none());
        assert!(parse_threads_url("https://www.threads.com/@zuck/post/ab").is_none());
        assert!(parse_threads_url("https://notthreads.net/@zuck/post/CuX_uyAB012").is_none());
        assert!(
            parse_threads_url("https://threads.com.evil.test/@zuck/post/CuX_uyAB012").is_none()
        );
    }
}
