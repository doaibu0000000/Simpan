pub mod facebook;
pub mod instagram;
pub mod threads;
pub mod tiktok;
pub mod x;
pub mod youtube;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::core::models::{MediaKind, Platform};

/// Hasil deteksi dan normalisasi URL yang seragam untuk seluruh 7 platform Simpan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedPlatformUrl {
    pub platform: Platform,
    pub original_url: String,
    pub normalized_url: String,
    pub content_id: Option<String>,
    pub kind_hint: MediaKind,
    pub is_short_link: bool,
    pub has_playlist: bool,
    pub playlist_id: Option<String>,
}

/// Mem-parsing input URL HTTP/HTTPS (termasuk URL tanpa skema seperti `youtu.be/...`).
pub fn parse_http_url(raw: &str) -> Option<Url> {
    let trimmed = raw.trim().trim_matches(|c| c == '<' || c == '>');
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }

    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        // Tolak skema non-HTTP seperti `javascript:`, `mailto:`, `file:`, atau `data:`.
        let before_slash = trimmed.split('/').next().unwrap_or("");
        if before_slash.contains(':') && !before_slash.contains('.') {
            return None;
        }
        if !before_slash.contains('.') {
            return None;
        }
        format!("https://{trimmed}")
    };

    let parsed = Url::parse(&candidate).ok()?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return None,
    }

    let host = parsed.host_str()?;
    if host.is_empty() || !host.contains('.') {
        return None;
    }

    Some(parsed)
}

/// Memeriksa kecocokan domain secara ketat (exact match atau subdomain sah)
/// untuk mencegah domain tiruan seperti `notyoutube.com` atau `youtube.com.evil.test`.
pub fn host_matches(host: &str, domain: &str) -> bool {
    let normalized_host = host.trim_end_matches('.').to_ascii_lowercase();
    let normalized_domain = domain.trim_end_matches('.').to_ascii_lowercase();

    normalized_host == normalized_domain
        || normalized_host.ends_with(&format!(".{normalized_domain}"))
}

/// Mengambil segmen path non-kosong dari URL.
pub fn path_segments(url: &Url) -> Vec<&str> {
    url.path_segments()
        .map(|segments| segments.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

/// Mengambil nilai query parameter pertama yang non-kosong untuk `key`.
pub fn query_param(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, v)| k == key && !v.trim().is_empty())
        .map(|(_, v)| v.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_http_url_accepts_https_and_bare_domains() {
        let with_scheme = parse_http_url("  https://youtu.be/dQw4w9WgXcQ  ").unwrap();
        assert_eq!(with_scheme.host_str(), Some("youtu.be"));

        let bare = parse_http_url("www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert_eq!(bare.scheme(), "https");
        assert_eq!(bare.host_str(), Some("www.youtube.com"));
    }

    #[test]
    fn parse_http_url_rejects_non_http_and_invalid_inputs() {
        assert!(parse_http_url("").is_none());
        assert!(parse_http_url("not a url").is_none());
        assert!(parse_http_url("javascript:alert(1)").is_none());
        assert!(parse_http_url("file:///C:/video.mp4").is_none());
        assert!(parse_http_url("ftp://youtube.com/watch?v=dQw4w9WgXcQ").is_none());
        assert!(parse_http_url("localhost/watch").is_none());
    }

    #[test]
    fn host_matches_prevents_lookalike_domains() {
        assert!(host_matches("youtube.com", "youtube.com"));
        assert!(host_matches("WWW.YouTube.COM", "youtube.com"));
        assert!(host_matches("m.youtube.com", "youtube.com"));
        assert!(!host_matches("notyoutube.com", "youtube.com"));
        assert!(!host_matches("youtube.com.evil.example", "youtube.com"));
    }
}
