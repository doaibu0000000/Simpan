use crate::core::models::{FormatOption, MediaKind, Platform};
use crate::core::platform::{host_matches, parse_http_url, path_segments, ParsedPlatformUrl};

const MIN_STATUS_ID_LEN: usize = 5;
const MAX_STATUS_ID_LEN: usize = 25;
const MAX_X_TITLE_CHARS: usize = 90;

const GENERIC_X_TITLES: [&str; 7] = [
    "x",
    "twitter",
    "post",
    "tweet",
    "video",
    "x video",
    "twitter video",
];

/// Mengekstrak handle `@username` dari URL status X/Twitter (mengabaikan `/i/status/<id>`).
pub fn extract_x_handle(raw: &str) -> Option<String> {
    let url = parse_http_url(raw)?;
    let segments = path_segments(&url);
    match segments.as_slice() {
        [user, "status" | "statuses", ..] if is_valid_x_handle(user) => Some(format!("@{user}")),
        _ => None,
    }
}

/// Mendeteksi apakah media X (Twitter) kemungkinan besar berupa animated GIF / video loop pendek
/// (di X, GIF disimpan sebagai MP4 pendek tanpa trek audio sama sekali).
pub fn is_likely_x_animated_gif(
    formats: &[FormatOption],
    duration_seconds: Option<u64>,
    raw_title: Option<&str>,
) -> bool {
    let has_gif_ext = formats
        .iter()
        .any(|f| f.extension.eq_ignore_ascii_case("gif"));
    if has_gif_ext {
        return true;
    }

    let video_formats: Vec<&FormatOption> = formats.iter().filter(|f| !f.is_audio_only).collect();
    let has_any_audio = formats.iter().any(|f| f.has_audio || f.is_audio_only);
    if !video_formats.is_empty() && !has_any_audio {
        // GIF di X selalu tidak memiliki audio dan umumnya berdurasi pendek (<= 60 dtk atau None).
        return duration_seconds.map(|d| d <= 60).unwrap_or(true);
    }

    let _ = raw_title;
    false
}

/// Membersihkan judul status X/Twitter (memangkas wrapper `"User on X: \"...\""` & tautan ekor
/// `https://t.co/...`) serta memberikan fallback rapi saat judul kosong atau hanya ID status.
pub fn format_x_clean_title(
    raw_title: Option<&str>,
    description: Option<&str>,
    uploader: Option<&str>,
    content_id: Option<&str>,
    is_gif: bool,
) -> String {
    let cleaned_id = content_id.map(str::trim).filter(|s| !s.is_empty());
    let cleaned_uploader = uploader.map(str::trim).filter(|s| !s.is_empty());

    if let Some(title) = clean_x_text(raw_title, cleaned_id) {
        return title;
    }

    if let Some(desc) = clean_x_text(description, cleaned_id) {
        return desc;
    }

    let kind_label = if is_gif { "GIF X" } else { "Postingan X" };
    match (cleaned_uploader, cleaned_id) {
        (Some(user), Some(id)) => format!("{kind_label} {user} ({id})"),
        (Some(user), None) => format!("{kind_label} {user}"),
        (None, Some(id)) => format!("{kind_label} ({id})"),
        (None, None) => format!("{kind_label} Publik"),
    }
}

fn clean_x_text(raw: Option<&str>, content_id: Option<&str>) -> Option<String> {
    let text = raw?;
    let first_line = text.lines().map(str::trim).find(|line| !line.is_empty())?;

    // Pangkas prefix standar yt-dlp: `<Nama> on X: "..."` atau `<Nama> on Twitter: "..."`
    let unwrapped = strip_x_author_prefix(first_line)
        .trim()
        .trim_matches('"')
        .trim_matches('\'');

    // Hapus token tautan media pendek `https://t.co/...` di akhir teks.
    let mut tokens: Vec<&str> = unwrapped.split_whitespace().collect();
    while let Some(last) = tokens.last() {
        let lower = last.to_ascii_lowercase();
        if lower.starts_with("https://t.co/") || lower.starts_with("http://t.co/") {
            tokens.pop();
        } else {
            break;
        }
    }

    let cleaned = tokens.join(" ");
    let trimmed = cleaned.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if GENERIC_X_TITLES.contains(&lower.as_str()) {
        return None;
    }

    if let Some(id) = content_id {
        if trimmed.eq_ignore_ascii_case(id)
            || lower == format!("status {id}")
            || lower == format!("tweet {id}")
        {
            return None;
        }
    }

    if trimmed.bytes().all(|b| b.is_ascii_digit()) && trimmed.len() >= MIN_STATUS_ID_LEN {
        return None;
    }

    let truncated: String = trimmed.chars().take(MAX_X_TITLE_CHARS).collect();
    let final_title = truncated.trim();
    if final_title.is_empty() {
        None
    } else {
        Some(final_title.to_string())
    }
}

fn strip_x_author_prefix(line: &str) -> &str {
    for marker in [" on X: ", " on Twitter: ", " - "] {
        if marker == " - " {
            continue;
        }
        if let Some((_, rest)) = line.split_once(marker) {
            return rest;
        }
    }
    line
}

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
        && matches!(
            normalized_host.as_str(),
            "x.com" | "www.x.com" | "mobile.x.com"
        );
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

        let twitter_url =
            parse_x_url("https://www.twitter.com/NASA/status/1890123456789012345?s=20&t=trackme")
                .expect("should parse www.twitter.com status URL");
        assert_eq!(
            twitter_url.normalized_url,
            "https://x.com/NASA/status/1890123456789012345"
        );

        let mobile_statuses =
            parse_x_url("mobile.twitter.com/dev_user/statuses/1890123456789012345/video/1?s=19")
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

        let i_web =
            parse_x_url("https://mobile.x.com/i/web/status/1890123456789012345?ref_src=twsrc")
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
        assert!(
            parse_x_url("https://x.com/rustlang/status/1890123456789012345/video/abc").is_none()
        );
    }

    #[test]
    fn x_title_cleaning_and_gif_detection_handle_blank_tco_and_silent_loops() {
        assert_eq!(
            extract_x_handle("https://x.com/rustlang/status/1890123456789012345").as_deref(),
            Some("@rustlang")
        );
        assert_eq!(
            extract_x_handle("https://x.com/i/status/1890123456789012345"),
            None
        );

        // Strip wrapper "on X:" dan tautan media t.co di akhir
        assert_eq!(
            format_x_clean_title(
                Some("Rust Lang on X: \"Rilis baru lebih cepat! https://t.co/abc123XYZ\""),
                None,
                Some("@rustlang"),
                Some("1890123456789012345"),
                false,
            ),
            "Rilis baru lebih cepat!"
        );

        // Jika status hanya berisi tautan t.co tanpa teks, fallback ke GIF X / Postingan X
        assert_eq!(
            format_x_clean_title(
                Some("Rust Lang on X: \"https://t.co/onlymedia\""),
                None,
                Some("@rustlang"),
                Some("1890123456789012345"),
                true,
            ),
            "GIF X @rustlang (1890123456789012345)"
        );

        // Deteksi GIF diam (MP4 tanpa audio)
        let silent_gif_formats = vec![FormatOption {
            format_id: "mp4-gif".to_string(),
            label: "480p MP4".to_string(),
            extension: "mp4".to_string(),
            resolution: Some("480p".to_string()),
            width: Some(480),
            height: Some(480),
            fps: Some(25),
            filesize_bytes: Some(420_000),
            has_video: true,
            has_audio: false,
            is_audio_only: false,
            ..Default::default()
        }];
        assert!(is_likely_x_animated_gif(&silent_gif_formats, Some(4), None));

        let regular_video_formats = vec![FormatOption {
            format_id: "hls-720".to_string(),
            label: "720p MP4".to_string(),
            extension: "mp4".to_string(),
            resolution: Some("720p".to_string()),
            width: Some(1280),
            height: Some(720),
            fps: Some(30),
            filesize_bytes: Some(5_000_000),
            has_video: true,
            has_audio: true,
            is_audio_only: false,
            ..Default::default()
        }];
        assert!(!is_likely_x_animated_gif(
            &regular_video_formats,
            Some(12),
            None
        ));
    }

    #[test]
    fn format_x_clean_title_handles_twitter_wrapper_and_description_fallback() {
        // Strip wrapper "on Twitter:" dan tautan t.co di akhir
        assert_eq!(
            format_x_clean_title(
                Some("Simpan App on Twitter: \"Demo klip pendek hari ini! http://t.co/xyz789\""),
                None,
                Some("@simpan"),
                Some("1890123456789012345"),
                false,
            ),
            "Demo klip pendek hari ini!"
        );

        // Saat judul hanya generik "Twitter", gunakan fallback dari description
        assert_eq!(
            format_x_clean_title(
                Some("Twitter"),
                Some("Cuplikan rilis fitur antrean baru https://t.co/demoLink"),
                Some("@simpan"),
                Some("1890123456789012345"),
                false,
            ),
            "Cuplikan rilis fitur antrean baru"
        );

        // Saat judul generik & deskripsi juga kosong/tautan saja, fallback ke Postingan X
        assert_eq!(
            format_x_clean_title(
                Some("Twitter"),
                Some("https://t.co/onlylink"),
                None,
                Some("1890123456789012345"),
                false,
            ),
            "Postingan X (1890123456789012345)"
        );
    }
}
