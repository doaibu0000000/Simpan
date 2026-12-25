//! Unified URL router, validator, and normalizer for the 7 supported public platforms:
//! YouTube, TikTok, Instagram, Threads, Facebook, X (Twitter), and Pinterest.

pub mod facebook;
pub mod instagram;
pub mod pinterest;
pub mod threads;
pub mod tiktok;
pub mod x;
pub mod youtube;

use std::collections::HashSet;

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

/// Kategori error terstruktur ketika input URL gagal dideteksi oleh router 7 platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformDetectionError {
    EmptyInput,
    InvalidUrl,
    UnsupportedPlatform { host: String },
    UnsupportedPath { platform: Platform },
}

impl PlatformDetectionError {
    pub fn code(&self) -> &'static str {
        match self {
            PlatformDetectionError::EmptyInput => "empty_input",
            PlatformDetectionError::InvalidUrl => "invalid_url",
            PlatformDetectionError::UnsupportedPlatform { .. } => "unsupported_platform",
            PlatformDetectionError::UnsupportedPath { .. } => "unsupported_path",
        }
    }

    pub fn message(&self) -> String {
        match self {
            PlatformDetectionError::EmptyInput => {
                "Masukkan tautan video terlebih dahulu.".to_string()
            }
            PlatformDetectionError::InvalidUrl => {
                "Format tautan tidak valid. Pastikan Anda menempel URL HTTP/HTTPS yang benar."
                    .to_string()
            }
            PlatformDetectionError::UnsupportedPlatform { host } => format!(
                "Domain '{host}' belum didukung. Simpan mendukung TikTok, YouTube, Instagram, Facebook, X, Pinterest, dan Threads."
            ),
            PlatformDetectionError::UnsupportedPath { platform } => format!(
                "Tautan {} ini tidak mengarah ke video/postingan publik yang dapat diunduh (misalnya halaman profil, pencarian, atau login).",
                platform.display_name()
            ),
        }
    }
}

/// Router terpadu yang mencoba mem-parsing URL ke seluruh 7 platform Simpan.
pub fn parse_supported_url(raw: &str) -> Option<ParsedPlatformUrl> {
    youtube::parse_youtube_url(raw)
        .or_else(|| tiktok::parse_tiktok_url(raw))
        .or_else(|| instagram::parse_instagram_url(raw))
        .or_else(|| threads::parse_threads_url(raw))
        .or_else(|| facebook::parse_facebook_url(raw))
        .or_else(|| x::parse_x_url(raw))
        .or_else(|| pinterest::parse_pinterest_url(raw))
}

/// Mendeteksi platform dari URL dan mengembalikan error terstruktur jika belum valid/didukung.
pub fn detect_platform_url(raw: &str) -> Result<ParsedPlatformUrl, PlatformDetectionError> {
    if raw.trim().is_empty() {
        return Err(PlatformDetectionError::EmptyInput);
    }

    let url = parse_http_url(raw).ok_or(PlatformDetectionError::InvalidUrl)?;
    if let Some(parsed) = parse_supported_url(raw) {
        return Ok(parsed);
    }

    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if let Some(platform) = identify_known_platform_host(&host) {
        return Err(PlatformDetectionError::UnsupportedPath { platform });
    }

    Err(PlatformDetectionError::UnsupportedPlatform { host })
}

/// Satu tautan valid yang berhasil dideteksi dari input batch multi-baris.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchParsedItem {
    pub line_number: usize,
    pub parsed: ParsedPlatformUrl,
}

/// Satu baris tidak valid atau tidak didukung dari input batch multi-baris.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchInvalidItem {
    pub line_number: usize,
    pub raw_url: String,
    pub error_code: String,
    pub message: String,
}

/// Laporan hasil parsing input batch multi-baris lengkap dengan deduplikasi URL ternormalisasi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchUrlParseReport {
    pub valid: Vec<BatchParsedItem>,
    pub invalid: Vec<BatchInvalidItem>,
    pub duplicate_count: usize,
    pub total_non_empty_lines: usize,
}

/// Mem-parsing input teks multi-baris (1 tautan per baris), melewati baris kosong & komentar `#`,
/// menormalisasi 7 platform yang didukung, dan menghilangkan duplikat berdasarkan `normalized_url`.
pub fn parse_batch_urls(raw_text: &str) -> BatchUrlParseReport {
    let mut valid = Vec::new();
    let mut invalid = Vec::new();
    let mut seen_normalized = HashSet::new();
    let mut duplicate_count = 0usize;
    let mut total_non_empty_lines = 0usize;

    for (idx, raw_line) in raw_text.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        total_non_empty_lines += 1;
        let line_number = idx + 1;

        match detect_platform_url(trimmed) {
            Ok(parsed) => {
                if seen_normalized.insert(parsed.normalized_url.clone()) {
                    valid.push(BatchParsedItem {
                        line_number,
                        parsed,
                    });
                } else {
                    duplicate_count += 1;
                }
            }
            Err(err) => {
                invalid.push(BatchInvalidItem {
                    line_number,
                    raw_url: trimmed.to_string(),
                    error_code: err.code().to_string(),
                    message: err.message(),
                });
            }
        }
    }

    BatchUrlParseReport {
        valid,
        invalid,
        duplicate_count,
        total_non_empty_lines,
    }
}

/// Mengenali apakah host termasuk salah satu dari 7 platform target meskipun path-nya bukan konten.
pub fn identify_known_platform_host(host: &str) -> Option<Platform> {
    if host_matches(host, "youtube.com")
        || host_matches(host, "youtu.be")
        || host_matches(host, "youtube-nocookie.com")
    {
        return Some(Platform::YouTube);
    }
    if host_matches(host, "tiktok.com") {
        return Some(Platform::TikTok);
    }
    if host_matches(host, "instagram.com") || host_matches(host, "instagr.am") {
        return Some(Platform::Instagram);
    }
    if host_matches(host, "threads.net") || host_matches(host, "threads.com") {
        return Some(Platform::Threads);
    }
    if host_matches(host, "facebook.com") || host_matches(host, "fb.watch") {
        return Some(Platform::Facebook);
    }
    if host_matches(host, "x.com") || host_matches(host, "twitter.com") {
        return Some(Platform::X);
    }
    if pinterest::is_pinterest_main_host(host) || pinterest::is_pinterest_short_host(host) {
        return Some(Platform::Pinterest);
    }
    None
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

    #[test]
    fn unified_router_detects_all_seven_supported_platforms() {
        let cases = [
            ("https://youtu.be/dQw4w9WgXcQ", Platform::YouTube),
            (
                "https://www.tiktok.com/@creator/video/7345678901234567890",
                Platform::TikTok,
            ),
            (
                "https://www.instagram.com/reel/C8xYz12AbCd/",
                Platform::Instagram,
            ),
            (
                "https://www.threads.com/@zuck/post/CuX_uyAB012",
                Platform::Threads,
            ),
            ("https://fb.watch/abcDEF1234/", Platform::Facebook),
            (
                "https://x.com/rustlang/status/1800000000000000000",
                Platform::X,
            ),
            ("https://pin.it/6AbCdEf99", Platform::Pinterest),
        ];

        for (url, expected_platform) in cases {
            let parsed = detect_platform_url(url)
                .unwrap_or_else(|err| panic!("expected {url} to succeed, got {err:?}"));
            assert_eq!(parsed.platform, expected_platform);
        }
    }

    #[test]
    fn unified_router_returns_structured_errors_for_invalid_and_unsupported_inputs() {
        assert_eq!(
            detect_platform_url("   "),
            Err(PlatformDetectionError::EmptyInput)
        );
        assert_eq!(
            detect_platform_url("bukan url sama sekali"),
            Err(PlatformDetectionError::InvalidUrl)
        );
        assert_eq!(
            detect_platform_url("https://vimeo.com/123456789"),
            Err(PlatformDetectionError::UnsupportedPlatform {
                host: "vimeo.com".to_string()
            })
        );
        assert_eq!(
            detect_platform_url("https://www.instagram.com/explore/"),
            Err(PlatformDetectionError::UnsupportedPath {
                platform: Platform::Instagram
            })
        );
    }

    #[test]
    fn parse_batch_urls_normalizes_deduplicates_and_reports_invalid_lines() {
        let input = concat!(
            "# daftar unduhan publik\n",
            "\n",
            "https://youtu.be/dQw4w9WgXcQ?si=track123\n",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&feature=share\n",
            "https://www.tiktok.com/@creator/video/7345678901234567890\n",
            "https://example.com/not-supported\n",
            "https://x.com/rustlang/status/1800000000000000000\n",
            "bukan-tautan\n",
        );

        let report = parse_batch_urls(input);
        assert_eq!(report.total_non_empty_lines, 6);
        assert_eq!(report.valid.len(), 3);
        assert_eq!(report.duplicate_count, 1);
        assert_eq!(report.invalid.len(), 2);

        assert_eq!(report.valid[0].line_number, 3);
        assert_eq!(report.valid[0].parsed.platform, Platform::YouTube);
        assert_eq!(report.valid[1].line_number, 5);
        assert_eq!(report.valid[1].parsed.platform, Platform::TikTok);
        assert_eq!(report.valid[2].line_number, 7);
        assert_eq!(report.valid[2].parsed.platform, Platform::X);

        assert_eq!(report.invalid[0].line_number, 6);
        assert_eq!(report.invalid[0].error_code, "unsupported_platform");
        assert_eq!(report.invalid[1].line_number, 8);
        assert_eq!(report.invalid[1].error_code, "invalid_url");
    }

    #[test]
    fn parse_batch_urls_handles_comments_blank_only_and_crlf_line_endings() {
        let comments_only = "   \r\n# catatan batch\r\n\t# komentar berindentasi\r\n   \n";
        let empty_report = parse_batch_urls(comments_only);
        assert!(empty_report.valid.is_empty());
        assert!(empty_report.invalid.is_empty());
        assert_eq!(empty_report.duplicate_count, 0);
        assert_eq!(empty_report.total_non_empty_lines, 0);

        let crlf_input = concat!(
            "# daftar Windows CRLF\r\n",
            "  https://youtu.be/dQw4w9WgXcQ  \r\n",
            "\r\n",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ\r\n",
            "https://pin.it/6AbCdEf99\r\n",
        );
        let report = parse_batch_urls(crlf_input);
        assert_eq!(report.total_non_empty_lines, 3);
        assert_eq!(report.valid.len(), 2);
        assert_eq!(report.duplicate_count, 1);
        assert!(report.invalid.is_empty());
        assert_eq!(report.valid[0].line_number, 2);
        assert_eq!(report.valid[0].parsed.platform, Platform::YouTube);
        assert_eq!(report.valid[1].line_number, 5);
        assert_eq!(report.valid[1].parsed.platform, Platform::Pinterest);
    }
}
