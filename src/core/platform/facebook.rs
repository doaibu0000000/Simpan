use crate::core::models::{MediaKind, Platform};
use crate::core::platform::{
    host_matches, parse_http_url, path_segments, query_param, ParsedPlatformUrl,
};

const MIN_VIDEO_ID_LEN: usize = 5;
const MAX_VIDEO_ID_LEN: usize = 32;
const MIN_SHARE_CODE_LEN: usize = 4;
const MAX_SHARE_CODE_LEN: usize = 64;
const MAX_FACEBOOK_TITLE_CHARS: usize = 90;

const GENERIC_FACEBOOK_TITLES: [&str; 9] = [
    "facebook",
    "facebook watch",
    "watch",
    "reel",
    "reels",
    "facebook reel",
    "facebook reels",
    "video",
    "facebook video",
];

/// Memeriksa apakah URL Facebook merujuk ke video pendek Reel (`/reel/`, `/reels/`, `/share/r/`).
pub fn is_facebook_reel_url(raw: &str) -> bool {
    let Some(url) = parse_http_url(raw) else {
        return false;
    };
    let segments = path_segments(&url);
    matches!(
        segments.as_slice(),
        ["reel" | "reels", ..] | ["share", "r", ..]
    )
}

/// Mengekstrak nama halaman dari URL `facebook.com/<page>/videos/<id>` sebagai fallback uploader.
pub fn extract_facebook_page_name(raw: &str) -> Option<String> {
    let url = parse_http_url(raw)?;
    let segments = path_segments(&url);
    match segments.as_slice() {
        [page, "videos", ..] if is_valid_page_slug(page) => Some((*page).to_string()),
        _ => None,
    }
}

/// Membersihkan judul video/reel Facebook dan menerapkan fallback cerdas bila metadata `yt-dlp`
/// kosong, generik (`"Facebook"`, `"Watch"`, `"Reel"`), atau hanya berupa ID angka mentah.
pub fn format_facebook_clean_title(
    raw_title: Option<&str>,
    description: Option<&str>,
    uploader: Option<&str>,
    content_id: Option<&str>,
    is_reel: bool,
) -> String {
    let cleaned_id = content_id.map(str::trim).filter(|s| !s.is_empty());
    let cleaned_uploader = uploader.map(str::trim).filter(|s| !s.is_empty());

    if let Some(title) = pick_meaningful_fb_text(raw_title, cleaned_id) {
        return title;
    }

    if let Some(desc_line) = pick_meaningful_fb_text(description, cleaned_id) {
        return desc_line;
    }

    let kind_label = if is_reel {
        "Reel Facebook"
    } else {
        "Video Facebook"
    };

    match (cleaned_uploader, cleaned_id) {
        (Some(page), Some(id)) => format!("{kind_label} {page} ({id})"),
        (Some(page), None) => format!("{kind_label} {page}"),
        (None, Some(id)) => format!("{kind_label} ({id})"),
        (None, None) => kind_label.to_string(),
    }
}

fn pick_meaningful_fb_text(raw: Option<&str>, content_id: Option<&str>) -> Option<String> {
    let text = raw?;
    let first_line = text.lines().map(str::trim).find(|line| !line.is_empty())?;

    let collapsed = first_line.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if GENERIC_FACEBOOK_TITLES.contains(&lower.as_str()) {
        return None;
    }

    if let Some(id) = content_id {
        if trimmed.eq_ignore_ascii_case(id)
            || lower == format!("video {id}")
            || lower == format!("reel {id}")
        {
            return None;
        }
    }

    if trimmed.bytes().all(|b| b.is_ascii_digit()) && trimmed.len() >= MIN_VIDEO_ID_LEN {
        return None;
    }

    let truncated: String = trimmed.chars().take(MAX_FACEBOOK_TITLE_CHARS).collect();
    let final_title = truncated.trim();
    if final_title.is_empty() {
        None
    } else {
        Some(final_title.to_string())
    }
}

const RESERVED_PAGE_PREFIXES: [&str; 19] = [
    "checkpoint",
    "dialog",
    "friends",
    "groups",
    "help",
    "login",
    "login.php",
    "marketplace",
    "messages",
    "privacy",
    "profile.php",
    "recover",
    "reel",
    "reels",
    "search",
    "settings",
    "share",
    "sharer",
    "sharer.php",
];

/// Mem-parsing dan menormalisasi URL video & reel publik Facebook:
/// - `fb.watch/<code>` (`is_short_link: true`)
/// - `facebook.com/watch/?v=<id>` dan `/watch?v=<id>` (termasuk `www.`, `m.`, `web.`)
/// - `facebook.com/reel/<id>` dan `/reels/<id>`
/// - `facebook.com/share/r/<code>` dan `/share/v/<code>` (`is_short_link: true`)
/// - `facebook.com/<page>/videos/<id>` (dan `/<page>/videos/<slug>/<id>`)
/// - `facebook.com/video.php?v=<id>`
///
/// Seluruh parameter query pelacakan (`mibextid`, `fs`, `s`, dll.) dibersihkan pada
/// `normalized_url`. Domain tiruan serta halaman profil/login ditolak secara eksplisit.
pub fn parse_facebook_url(raw: &str) -> Option<ParsedPlatformUrl> {
    let url = parse_http_url(raw)?;
    let host = url.host_str()?;
    let normalized_host = host.trim_end_matches('.').to_ascii_lowercase();
    let original_url = raw.trim().to_string();
    let segments = path_segments(&url);

    // 1. Short link domain: fb.watch/<code>
    if host_matches(host, "fb.watch") {
        if !matches!(normalized_host.as_str(), "fb.watch" | "www.fb.watch") {
            return None;
        }
        if segments.len() != 1 {
            return None;
        }
        let code = segments[0];
        if !is_valid_share_code(code) {
            return None;
        }

        return Some(build_result(
            original_url,
            format!("https://fb.watch/{code}"),
            code.to_string(),
            true,
        ));
    }

    // 2. Host utama Facebook (www., m., web., apex)
    if !host_matches(host, "facebook.com")
        || !matches!(
            normalized_host.as_str(),
            "facebook.com" | "www.facebook.com" | "m.facebook.com" | "web.facebook.com"
        )
    {
        return None;
    }

    match segments.as_slice() {
        // facebook.com/watch/?v=<id> atau /watch/live/?v=<id>
        ["watch"] | ["watch", "live"] => {
            let video_id = query_param(&url, "v").filter(|id| is_valid_numeric_id(id))?;
            Some(build_result(
                original_url,
                format!("https://www.facebook.com/watch/?v={video_id}"),
                video_id,
                false,
            ))
        }

        // facebook.com/video.php?v=<id>
        ["video.php"] => {
            let video_id = query_param(&url, "v").filter(|id| is_valid_numeric_id(id))?;
            Some(build_result(
                original_url,
                format!("https://www.facebook.com/watch/?v={video_id}"),
                video_id,
                false,
            ))
        }

        // facebook.com/reel/<id>, /reels/<id>, atau /videos/<id>
        ["reel" | "reels", id] if is_valid_numeric_id(id) => Some(build_result(
            original_url,
            format!("https://www.facebook.com/reel/{id}"),
            (*id).to_string(),
            false,
        )),
        ["videos", id] if is_valid_numeric_id(id) => Some(build_result(
            original_url,
            format!("https://www.facebook.com/watch/?v={id}"),
            (*id).to_string(),
            false,
        )),

        // facebook.com/share/r/<code>, /share/v/<code>, atau /share/p/<code>
        ["share", kind @ ("r" | "v" | "p"), code] if is_valid_share_code(code) => {
            Some(build_result(
                original_url,
                format!("https://www.facebook.com/share/{kind}/{code}"),
                (*code).to_string(),
                true,
            ))
        }

        // facebook.com/<page>/reel/<id> atau /<page>/reels/<id>
        [page, "reel" | "reels", id] if is_valid_page_slug(page) && is_valid_numeric_id(id) => {
            Some(build_result(
                original_url,
                format!("https://www.facebook.com/reel/{id}"),
                (*id).to_string(),
                false,
            ))
        }

        // facebook.com/<page>/videos/<id>
        [page, "videos", id] if is_valid_page_slug(page) && is_valid_numeric_id(id) => {
            Some(build_result(
                original_url,
                format!("https://www.facebook.com/{page}/videos/{id}"),
                (*id).to_string(),
                false,
            ))
        }

        // facebook.com/<page>/videos/<title-slug>/<id>
        [page, "videos", _slug, id] if is_valid_page_slug(page) && is_valid_numeric_id(id) => {
            Some(build_result(
                original_url,
                format!("https://www.facebook.com/{page}/videos/{id}"),
                (*id).to_string(),
                false,
            ))
        }

        _ => None,
    }
}

fn build_result(
    original_url: String,
    normalized_url: String,
    content_id: String,
    is_short_link: bool,
) -> ParsedPlatformUrl {
    ParsedPlatformUrl {
        platform: Platform::Facebook,
        original_url,
        normalized_url,
        content_id: Some(content_id),
        kind_hint: MediaKind::Video,
        is_short_link,
        has_playlist: false,
        playlist_id: None,
    }
}

fn is_valid_numeric_id(candidate: &str) -> bool {
    (MIN_VIDEO_ID_LEN..=MAX_VIDEO_ID_LEN).contains(&candidate.len())
        && candidate.bytes().all(|b| b.is_ascii_digit())
}

fn is_valid_share_code(candidate: &str) -> bool {
    (MIN_SHARE_CODE_LEN..=MAX_SHARE_CODE_LEN).contains(&candidate.len())
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_valid_page_slug(candidate: &str) -> bool {
    if candidate.is_empty() || candidate.len() > 128 {
        return false;
    }

    let lower = candidate.to_ascii_lowercase();
    if RESERVED_PAGE_PREFIXES.contains(&lower.as_str()) || lower == "watch" {
        return false;
    }

    candidate
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
        && candidate.bytes().any(|b| b.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fb_watch_short_links_and_strips_tracking() {
        let parsed = parse_facebook_url("https://fb.watch/rK12aBcDeF/?mibextid=Nif5oz&fs=e&s=cl")
            .expect("should parse fb.watch short link");

        assert_eq!(parsed.platform, Platform::Facebook);
        assert_eq!(parsed.content_id.as_deref(), Some("rK12aBcDeF"));
        assert_eq!(parsed.normalized_url, "https://fb.watch/rK12aBcDeF");
        assert_eq!(parsed.kind_hint, MediaKind::Video);
        assert!(parsed.is_short_link);
        assert!(!parsed.has_playlist);
        assert_eq!(parsed.playlist_id, None);

        let bare = parse_facebook_url("fb.watch/Xy98_76-ab/")
            .expect("should parse bare-scheme fb.watch link");
        assert!(bare.is_short_link);
        assert_eq!(bare.normalized_url, "https://fb.watch/Xy98_76-ab");
    }

    #[test]
    fn parses_watch_and_video_php_urls_across_subdomains() {
        let watch_slash = parse_facebook_url(
            "https://www.facebook.com/watch/?v=1234567890123456&mibextid=abc&fs=e",
        )
        .expect("should parse /watch/?v=");
        assert_eq!(watch_slash.content_id.as_deref(), Some("1234567890123456"));
        assert_eq!(
            watch_slash.normalized_url,
            "https://www.facebook.com/watch/?v=1234567890123456"
        );
        assert!(!watch_slash.is_short_link);

        let watch_no_slash = parse_facebook_url("https://m.facebook.com/watch?v=9876543210123&s=1")
            .expect("should parse m.facebook.com/watch?v=");
        assert_eq!(
            watch_no_slash.normalized_url,
            "https://www.facebook.com/watch/?v=9876543210123"
        );

        let video_php =
            parse_facebook_url("https://web.facebook.com/video.php?v=555666777888&mibextid=xyz")
                .expect("should parse web.facebook.com/video.php?v=");
        assert_eq!(video_php.content_id.as_deref(), Some("555666777888"));
        assert_eq!(
            video_php.normalized_url,
            "https://www.facebook.com/watch/?v=555666777888"
        );
        assert!(!video_php.is_short_link);
    }

    #[test]
    fn parses_reels_share_links_and_page_videos() {
        let reel = parse_facebook_url(
            "https://www.facebook.com/reel/987654321098765/?s=single_unit&mibextid=xyz",
        )
        .expect("should parse Facebook reel URL");
        assert_eq!(reel.content_id.as_deref(), Some("987654321098765"));
        assert_eq!(
            reel.normalized_url,
            "https://www.facebook.com/reel/987654321098765"
        );
        assert!(!reel.is_short_link);

        let share_r =
            parse_facebook_url("https://www.facebook.com/share/r/1A2b3C4d5E/?mibextid=wwXIfr")
                .expect("should parse /share/r/");
        assert!(share_r.is_short_link);
        assert_eq!(share_r.content_id.as_deref(), Some("1A2b3C4d5E"));
        assert_eq!(
            share_r.normalized_url,
            "https://www.facebook.com/share/r/1A2b3C4d5E"
        );

        let share_v = parse_facebook_url("https://m.facebook.com/share/v/1XyZ987654/?fs=e")
            .expect("should parse /share/v/");
        assert!(share_v.is_short_link);
        assert_eq!(
            share_v.normalized_url,
            "https://www.facebook.com/share/v/1XyZ987654"
        );

        let page_video =
            parse_facebook_url("https://web.facebook.com/Meta.Official/videos/123456789012345/")
                .expect("should parse /<page>/videos/<id>");
        assert!(!page_video.is_short_link);
        assert_eq!(page_video.content_id.as_deref(), Some("123456789012345"));
        assert_eq!(
            page_video.normalized_url,
            "https://www.facebook.com/Meta.Official/videos/123456789012345"
        );

        let slugged_video = parse_facebook_url(
            "https://facebook.com/Meta/videos/product-demo-2026/123456789012345/?mibextid=abc",
        )
        .expect("should parse /<page>/videos/<slug>/<id>");
        assert_eq!(
            slugged_video.normalized_url,
            "https://www.facebook.com/Meta/videos/123456789012345"
        );
    }

    #[test]
    fn rejects_lookalike_domains_profiles_login_and_invalid_paths() {
        // Domain tiruan & subdomain tidak relevan
        assert!(parse_facebook_url("https://notfacebook.com/watch/?v=1234567890123").is_none());
        assert!(
            parse_facebook_url("https://facebook.com.evil.test/reel/987654321098765").is_none()
        );
        assert!(parse_facebook_url("https://notfb.watch/rK12aBcDeF").is_none());
        assert!(parse_facebook_url("https://fb.watch.evil.test/rK12aBcDeF").is_none());
        assert!(
            parse_facebook_url("https://developers.facebook.com/Meta/videos/123456789012345")
                .is_none()
        );

        // Profil, login, dan path non-video
        assert!(parse_facebook_url("https://www.facebook.com/zuck").is_none());
        assert!(
            parse_facebook_url("https://www.facebook.com/profile.php?id=10001234567").is_none()
        );
        assert!(parse_facebook_url("https://www.facebook.com/login").is_none());
        assert!(parse_facebook_url("https://www.facebook.com/login.php").is_none());
        assert!(parse_facebook_url("https://www.facebook.com/login/videos/123456789012").is_none());
        assert!(parse_facebook_url("https://www.facebook.com/watch/").is_none());
        assert!(parse_facebook_url("https://www.facebook.com/video.php").is_none());
        assert!(parse_facebook_url("https://www.facebook.com/share/g/1A2b3C4d5E").is_none());
        assert!(parse_facebook_url("https://www.facebook.com/share/p/1A2b3C4d5E").is_some());
        assert!(parse_facebook_url("https://www.facebook.com/videos/10153231379946729").is_some());

        // ID & short code tidak valid
        assert!(parse_facebook_url("https://www.facebook.com/watch/?v=abc").is_none());
        assert!(parse_facebook_url("https://www.facebook.com/reel/notnumeric").is_none());
        assert!(parse_facebook_url("https://www.facebook.com/Meta/videos/123").is_none());
        assert!(parse_facebook_url("https://fb.watch/").is_none());
        assert!(parse_facebook_url("https://fb.watch/ab").is_none());
        assert!(parse_facebook_url("https://fb.watch/rK12aBcDeF/extra").is_none());
    }

    #[test]
    fn facebook_title_fallback_and_reel_helpers_handle_blank_generic_and_id_titles() {
        assert!(is_facebook_reel_url(
            "https://www.facebook.com/reel/987654321098765"
        ));
        assert!(is_facebook_reel_url(
            "https://www.facebook.com/share/r/1A2b3C4d5E"
        ));
        assert!(!is_facebook_reel_url(
            "https://www.facebook.com/watch/?v=1234567890123456"
        ));

        assert_eq!(
            extract_facebook_page_name(
                "https://www.facebook.com/Meta.Official/videos/123456789012345"
            )
            .as_deref(),
            Some("Meta.Official")
        );
        assert_eq!(
            extract_facebook_page_name("https://www.facebook.com/reel/987654321098765"),
            None
        );

        // Judul generik "Facebook Watch" jatuh ke deskripsi baris pertama.
        assert_eq!(
            format_facebook_clean_title(
                Some("Facebook Watch"),
                Some("\nHighlight Peluncuran Produk 2026\nDetail lengkap di komentar"),
                Some("Meta.Official"),
                Some("123456789012345"),
                false,
            ),
            "Highlight Peluncuran Produk 2026"
        );

        // Judul kosong & deskripsi hanya angka ID jatuh ke label Reel + halaman + ID.
        assert_eq!(
            format_facebook_clean_title(
                Some("   "),
                Some("987654321098765"),
                Some("KreatorID"),
                Some("987654321098765"),
                true,
            ),
            "Reel Facebook KreatorID (987654321098765)"
        );
    }
}
