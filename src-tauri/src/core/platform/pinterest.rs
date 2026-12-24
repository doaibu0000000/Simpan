use crate::core::models::{MediaKind, Platform};
use crate::core::platform::{host_matches, parse_http_url, path_segments, ParsedPlatformUrl};

const MIN_PIN_ID_LEN: usize = 5;
const MAX_PIN_ID_LEN: usize = 32;
const MIN_SHORT_CODE_LEN: usize = 4;
const MAX_SHORT_CODE_LEN: usize = 32;
const MAX_PINTEREST_TITLE_CHARS: usize = 90;

const GENERIC_PINTEREST_TITLES: [&str; 8] = [
    "pinterest",
    "pin",
    "video pin",
    "idea pin",
    "pinterest video",
    "pinterest pin",
    "gif",
    "video",
];

/// Mengekstrak judul terbaca dari slug URL Pinterest modern (`/pin/minimalist-desk-setup--12345/`).
pub fn extract_pinterest_slug_title(raw: &str) -> Option<String> {
    let url = parse_http_url(raw)?;
    let segments = path_segments(&url);
    let ["pin", pin_segment, ..] = segments.as_slice() else {
        return None;
    };

    let (slug, trailing_id) = pin_segment.rsplit_once("--")?;
    if !is_valid_numeric_pin_id(trailing_id) {
        return None;
    }

    let words: Vec<String> = slug
        .split(['-', '_'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect();

    if words.is_empty() {
        return None;
    }

    let joined = words.join(" ");
    let truncated: String = joined.chars().take(MAX_PINTEREST_TITLE_CHARS).collect();
    Some(truncated.trim().to_string())
}

/// Membersihkan judul Pin Pinterest dengan fallback berurutan:
/// 1. Judul asli non-generik dari `yt-dlp`.
/// 2. Baris pertama deskripsi Pin (jika ada).
/// 3. Judul hasil ekstrak slug URL asli (`/pin/<slug>--<id>/`).
/// 4. Label rapi `Pin GIF Pinterest` / `Video Pin Pinterest` + uploader/ID.
pub fn format_pinterest_clean_title(
    raw_title: Option<&str>,
    description: Option<&str>,
    original_url: &str,
    uploader: Option<&str>,
    content_id: Option<&str>,
    is_gif: bool,
) -> String {
    let cleaned_id = content_id.map(str::trim).filter(|s| !s.is_empty());
    let cleaned_uploader = uploader.map(str::trim).filter(|s| !s.is_empty());

    if let Some(title) = pick_meaningful_pinterest_text(raw_title, cleaned_id) {
        return title;
    }

    if let Some(desc) = pick_meaningful_pinterest_text(description, cleaned_id) {
        return desc;
    }

    if let Some(slug_title) = extract_pinterest_slug_title(original_url) {
        return slug_title;
    }

    let kind_label = if is_gif {
        "Pin GIF Pinterest"
    } else {
        "Video Pin Pinterest"
    };

    match (cleaned_uploader, cleaned_id) {
        (Some(user), Some(id)) => format!("{kind_label} {user} ({id})"),
        (Some(user), None) => format!("{kind_label} {user}"),
        (None, Some(id)) => format!("{kind_label} ({id})"),
        (None, None) => kind_label.to_string(),
    }
}

fn pick_meaningful_pinterest_text(raw: Option<&str>, content_id: Option<&str>) -> Option<String> {
    let text = raw?;
    let first_line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let collapsed = first_line.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if GENERIC_PINTEREST_TITLES.contains(&lower.as_str()) {
        return None;
    }

    if let Some(id) = content_id {
        if trimmed.eq_ignore_ascii_case(id)
            || lower == format!("pin {id}")
            || lower == format!("pin #{id}")
        {
            return None;
        }
    }

    if trimmed.bytes().all(|b| b.is_ascii_digit()) && trimmed.len() >= MIN_PIN_ID_LEN {
        return None;
    }

    let truncated: String = trimmed.chars().take(MAX_PINTEREST_TITLE_CHARS).collect();
    let final_title = truncated.trim();
    if final_title.is_empty() {
        None
    } else {
        Some(final_title.to_string())
    }
}

const PINTEREST_MAIN_DOMAINS: [&str; 29] = [
    "pinterest.com",
    "pinterest.co.id",
    "pinterest.co.uk",
    "pinterest.de",
    "pinterest.fr",
    "pinterest.jp",
    "pinterest.ca",
    "pinterest.com.au",
    "pinterest.es",
    "pinterest.it",
    "pinterest.ph",
    "pinterest.co.kr",
    "pinterest.cl",
    "pinterest.com.mx",
    "pinterest.com.br",
    "pinterest.com.vn",
    "pinterest.com.my",
    "pinterest.sg",
    "pinterest.co.za",
    "pinterest.com.tr",
    "pinterest.at",
    "pinterest.ch",
    "pinterest.dk",
    "pinterest.ie",
    "pinterest.nz",
    "pinterest.pt",
    "pinterest.se",
    "pinterest.ru",
    "pinterest.co.in",
];

/// Memeriksa apakah host termasuk domain resmi Pinterest (bukan `pin.it` short link).
pub(crate) fn is_pinterest_main_host(host: &str) -> bool {
    PINTEREST_MAIN_DOMAINS
        .iter()
        .any(|domain| host_matches(host, domain))
}

/// Memeriksa apakah host termasuk short-link resmi `pin.it`.
pub(crate) fn is_pinterest_short_host(host: &str) -> bool {
    host_matches(host, "pin.it")
}

/// Mem-parsing dan menormalisasi URL konten publik Pinterest:
/// - `pinterest.com/pin/<id>/` (termasuk subdomain regional seperti `id.pinterest.com`, `www.`, `m.`, serta ccTLD resmi seperti `pinterest.co.uk`, `pinterest.jp`)
/// - `pinterest.com/pin/<slug>--<id>/` (format slug pin modern)
/// - Short link: `pin.it/<code>` (`is_short_link: true`)
///
/// Seluruh parameter query pelacakan (`invite_code`, `sender`, `sfo`, `utm_*`) dibersihkan.
/// Domain tiruan dan halaman non-pin (`/ideas/`, `/search/`, profil) ditolak.
pub fn parse_pinterest_url(raw: &str) -> Option<ParsedPlatformUrl> {
    let url = parse_http_url(raw)?;
    let host = url.host_str()?;

    let is_short_domain = is_pinterest_short_host(host);
    let is_main_domain = is_pinterest_main_host(host);

    if !is_short_domain && !is_main_domain {
        return None;
    }

    let original_url = raw.trim().to_string();
    let segments = path_segments(&url);

    if is_short_domain {
        if segments.len() != 1 {
            return None;
        }
        let code = segments[0];
        if !is_valid_short_code(code) {
            return None;
        }

        return Some(ParsedPlatformUrl {
            platform: Platform::Pinterest,
            original_url,
            normalized_url: format!("https://pin.it/{code}"),
            content_id: Some(code.to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: true,
            has_playlist: false,
            playlist_id: None,
        });
    }

    match segments.as_slice() {
        ["pin", pin_segment, ..] => {
            let pin_id = extract_pin_id(pin_segment)?;
            Some(ParsedPlatformUrl {
                platform: Platform::Pinterest,
                original_url,
                normalized_url: format!("https://www.pinterest.com/pin/{pin_id}/"),
                content_id: Some(pin_id.to_string()),
                kind_hint: MediaKind::Video,
                is_short_link: false,
                has_playlist: false,
                playlist_id: None,
            })
        }
        _ => None,
    }
}

fn extract_pin_id(segment: &str) -> Option<&str> {
    if is_valid_numeric_pin_id(segment) {
        return Some(segment);
    }

    // Format modern Pinterest dengan slug: `/pin/video-demo-slug--123456789012345678/`
    if let Some((_, trailing_id)) = segment.rsplit_once("--") {
        if is_valid_numeric_pin_id(trailing_id) {
            return Some(trailing_id);
        }
    }

    None
}

fn is_valid_numeric_pin_id(candidate: &str) -> bool {
    (MIN_PIN_ID_LEN..=MAX_PIN_ID_LEN).contains(&candidate.len())
        && candidate.bytes().all(|b| b.is_ascii_digit())
}

fn is_valid_short_code(candidate: &str) -> bool {
    (MIN_SHORT_CODE_LEN..=MAX_SHORT_CODE_LEN).contains(&candidate.len())
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_regional_pin_urls_and_strips_tracking_queries() {
        let standard = parse_pinterest_url(
            "https://www.pinterest.com/pin/123456789012345678/?invite_code=abc&sender=99&sfo=1",
        )
        .expect("should parse standard Pinterest pin URL");

        assert_eq!(standard.platform, Platform::Pinterest);
        assert_eq!(standard.content_id.as_deref(), Some("123456789012345678"));
        assert_eq!(standard.kind_hint, MediaKind::Video);
        assert!(!standard.is_short_link);
        assert_eq!(
            standard.normalized_url,
            "https://www.pinterest.com/pin/123456789012345678/"
        );

        let regional = parse_pinterest_url("https://id.pinterest.com/pin/987654321098765/")
            .expect("should parse Indonesian Pinterest subdomain");
        assert_eq!(regional.content_id.as_deref(), Some("987654321098765"));
        assert_eq!(
            regional.normalized_url,
            "https://www.pinterest.com/pin/987654321098765/"
        );

        let cctld = parse_pinterest_url("https://www.pinterest.co.uk/pin/555666777888/")
            .expect("should parse UK Pinterest ccTLD");
        assert_eq!(cctld.content_id.as_deref(), Some("555666777888"));
    }

    #[test]
    fn parses_slugged_pin_and_pin_it_short_links() {
        let slugged = parse_pinterest_url(
            "https://www.pinterest.com/pin/minimalist-desk-setup--1234567890123456/",
        )
        .expect("should parse slugged Pinterest pin");
        assert_eq!(slugged.content_id.as_deref(), Some("1234567890123456"));
        assert_eq!(
            slugged.normalized_url,
            "https://www.pinterest.com/pin/1234567890123456/"
        );

        let short = parse_pinterest_url("pin.it/6AbCdEf99?utm_source=share")
            .expect("should parse bare-scheme pin.it short link");
        assert!(short.is_short_link);
        assert_eq!(short.content_id.as_deref(), Some("6AbCdEf99"));
        assert_eq!(short.normalized_url, "https://pin.it/6AbCdEf99");
    }

    #[test]
    fn parses_mobile_pinterest_and_www_pin_it_with_query_and_fragment() {
        let mobile = parse_pinterest_url(
            "https://m.pinterest.com/pin/12345678901234567/?utm_source=copy&sfo=1#comments",
        )
        .expect("should parse m.pinterest.com pin URL with query and fragment");
        assert_eq!(mobile.platform, Platform::Pinterest);
        assert!(!mobile.is_short_link);
        assert_eq!(mobile.content_id.as_deref(), Some("12345678901234567"));
        assert_eq!(
            mobile.normalized_url,
            "https://www.pinterest.com/pin/12345678901234567/"
        );

        let www_short = parse_pinterest_url(
            "https://www.pin.it/9XyZ_Ab-12/?invite_code=abc#share",
        )
        .expect("should parse www.pin.it short link with query and fragment");
        assert!(www_short.is_short_link);
        assert_eq!(www_short.content_id.as_deref(), Some("9XyZ_Ab-12"));
        assert_eq!(www_short.normalized_url, "https://pin.it/9XyZ_Ab-12");

        assert!(parse_pinterest_url("https://notpin.it/9XyZ_Ab-12").is_none());
        assert!(parse_pinterest_url("https://pin.it.evil.test/9XyZ_Ab-12").is_none());
    }

    #[test]
    fn rejects_non_pin_pages_malformed_ids_and_lookalike_domains() {
        assert!(parse_pinterest_url("https://www.pinterest.com/ideas/").is_none());
        assert!(parse_pinterest_url("https://www.pinterest.com/search/pins/?q=video").is_none());
        assert!(parse_pinterest_url("https://www.pinterest.com/doaibu/").is_none());
        assert!(parse_pinterest_url("https://www.pinterest.com/pin/123/").is_none());
        assert!(parse_pinterest_url("https://www.pinterest.com/pin/not-numeric/").is_none());
        assert!(parse_pinterest_url("https://pin.it/a/b").is_none());
        assert!(parse_pinterest_url("https://notpinterest.com/pin/1234567890/").is_none());
        assert!(parse_pinterest_url("https://pinterest.com.evil.test/pin/1234567890/").is_none());
    }

    #[test]
    fn pinterest_slug_and_title_fallbacks_handle_blank_generic_and_gif_pins() {
        assert_eq!(
            extract_pinterest_slug_title(
                "https://www.pinterest.com/pin/minimalist-desk-setup--1234567890123456/"
            )
            .as_deref(),
            Some("Minimalist Desk Setup")
        );
        assert_eq!(
            extract_pinterest_slug_title("https://www.pinterest.com/pin/1234567890123456/"),
            None
        );

        // Judul kosong/generik memanfaatkan slug URL jika deskripsi juga kosong.
        assert_eq!(
            format_pinterest_clean_title(
                Some("Pinterest"),
                None,
                "https://www.pinterest.com/pin/minimalist-desk-setup--1234567890123456/",
                None,
                Some("1234567890123456"),
                false,
            ),
            "Minimalist Desk Setup"
        );

        // Pin GIF tanpa judul, deskripsi, dan slug jatuh ke label Pin GIF Pinterest + ID.
        assert_eq!(
            format_pinterest_clean_title(
                Some("   "),
                Some("1234567890123456"),
                "https://www.pinterest.com/pin/1234567890123456/",
                Some("DesainStudio"),
                Some("1234567890123456"),
                true,
            ),
            "Pin GIF Pinterest DesainStudio (1234567890123456)"
        );
    }
}
