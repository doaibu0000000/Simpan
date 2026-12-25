use crate::core::models::{DownloadQualityPreset, MediaKind, Platform};
use crate::core::platform::{host_matches, parse_http_url, path_segments, ParsedPlatformUrl};

const MIN_CONTENT_ID_LEN: usize = 5;
const MAX_CONTENT_ID_LEN: usize = 32;
const MIN_SHORT_CODE_LEN: usize = 4;
const MAX_SHORT_CODE_LEN: usize = 32;
const MAX_TIKTOK_CAPTION_CHARS: usize = 72;

/// Urutan preferensi format `yt-dlp -S` untuk video vertikal TikTok agar kompatibel luas (H.264/MP4).
pub const TIKTOK_VIDEO_SORT_SPEC: &str = "vcodec:h264,res,ext:mp4:m4a";

/// Template nama file rapi bawaan untuk video publik TikTok.
pub const TIKTOK_VIDEO_OUTPUT_TEMPLATE: &str =
    "%(uploader,creator|TikTok).40B - %(title).80B [%(id)s].%(ext)s";

/// Template nama file rapi bawaan untuk ekstraksi sound/audio publik TikTok.
pub const TIKTOK_SOUND_OUTPUT_TEMPLATE: &str =
    "%(uploader,creator|TikTok).40B - %(title).70B (Sound) [%(id)s].%(ext)s";

/// Mengekstrak handle `@username` dari URL TikTok standar (`/video/` atau `/photo/`).
pub fn extract_tiktok_handle(raw: &str) -> Option<String> {
    let url = parse_http_url(raw)?;
    let segments = path_segments(&url);
    let first = segments.first().copied()?;
    if is_valid_tiktok_handle(first) {
        Some(first.to_string())
    } else {
        None
    }
}

/// Membersihkan judul/caption TikTok dari tumpukan hashtag ekor (`#fyp #viral ...`)
/// serta menyediakan fallback judul rapi bila caption kosong atau hanya berisi hashtag/ID.
pub fn format_tiktok_clean_title(
    raw_title: Option<&str>,
    uploader: Option<&str>,
    content_id: Option<&str>,
) -> String {
    let cleaned_uploader = uploader.map(str::trim).filter(|s| !s.is_empty());
    let cleaned_id = content_id.map(str::trim).filter(|s| !s.is_empty());

    if let Some(raw) = raw_title.map(str::trim).filter(|s| !s.is_empty()) {
        let tokens: Vec<&str> = raw.split_whitespace().collect();
        // Pangkas blok hashtag di bagian akhir caption bila masih ada teks utama di depannya.
        let mut end = tokens.len();
        while end > 0 && tokens[end - 1].starts_with('#') {
            end -= 1;
        }

        let core_caption = if end > 0 {
            tokens[..end].join(" ")
        } else {
            // Jika seluruh caption hanyalah hashtag, ambil maks 3 tag tanpa tanda `#` agar tetap informatif.
            tokens
                .iter()
                .take(3)
                .map(|tag| tag.trim_start_matches('#'))
                .filter(|tag| !tag.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        };

        let trimmed_core = core_caption.trim();
        let is_just_raw_id = cleaned_id
            .map(|id| trimmed_core.eq_ignore_ascii_case(id))
            .unwrap_or(false);

        if !trimmed_core.is_empty() && !is_just_raw_id {
            let truncated: String = trimmed_core
                .chars()
                .take(MAX_TIKTOK_CAPTION_CHARS)
                .collect();
            return truncated.trim().to_string();
        }
    }

    match (cleaned_uploader, cleaned_id) {
        (Some(user), Some(id)) => format!("TikTok {user} ({id})"),
        (Some(user), None) => format!("Video Publik TikTok {user}"),
        (None, Some(id)) => format!("Video Publik TikTok ({id})"),
        (None, None) => "Video Publik TikTok".to_string(),
    }
}

/// Membentuk stem nama file rapi untuk konten TikTok (video maupun ekstraksi sound publik).
/// Untuk mode sound (`is_audio_sound = true`), menandai hasil dengan `(Sound TikTok)` agar
/// mudah dibedakan di folder Unduhan/Musik pengguna.
pub fn build_tiktok_filename_stem(
    raw_title: Option<&str>,
    uploader: Option<&str>,
    content_id: Option<&str>,
    is_audio_sound: bool,
) -> String {
    let base_title = format_tiktok_clean_title(raw_title, uploader, content_id);
    let cleaned_uploader = uploader.map(str::trim).filter(|s| !s.is_empty());

    let mut stem = match cleaned_uploader {
        Some(user)
            if !base_title
                .to_ascii_lowercase()
                .contains(&user.to_ascii_lowercase()) =>
        {
            format!("{user} - {base_title}")
        }
        _ => base_title,
    };

    if is_audio_sound && !stem.to_ascii_lowercase().contains("sound") {
        stem.push_str(" (Sound TikTok)");
    }

    stem
}

/// Merakit format selector `yt-dlp` yang sadar rasio vertikal/portrait (9:16) untuk TikTok.
///
/// Video vertikal TikTok 1080p memiliki dimensi `1080x1920` (`height = 1920`, `width = 1080`),
/// sehingga pengecekan `width<=N` mencegah `yt-dlp` menurunkan resolusi secara keliru.
pub fn build_tiktok_video_format_selector(preset: &DownloadQualityPreset) -> Option<String> {
    match preset {
        DownloadQualityPreset::Best => Some("bv*+ba/b".to_string()),
        DownloadQualityPreset::P1080 => Some(
            "bv*[width<=1080]+ba/bv*[height<=1080]+ba/b[width<=1080]/b[height<=1080]/b".to_string(),
        ),
        DownloadQualityPreset::P720 => Some(
            "bv*[width<=720]+ba/bv*[height<=720]+ba/b[width<=720]/b[height<=720]/b".to_string(),
        ),
        DownloadQualityPreset::P480 => Some(
            "bv*[width<=480]+ba/bv*[height<=480]+ba/b[width<=480]/b[height<=480]/b".to_string(),
        ),
        DownloadQualityPreset::AudioMp3
        | DownloadQualityPreset::AudioM4a
        | DownloadQualityPreset::SubtitleOnly
        | DownloadQualityPreset::Custom(_) => None,
    }
}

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
        assert!(
            parse_tiktok_url("https://nottiktok.com/@user/video/6718335390845095173").is_none()
        );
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
        assert!(
            parse_tiktok_url("https://www.tiktok.com/scout2015/video/6718335390845095173")
                .is_none()
        );
        assert!(parse_tiktok_url("https://www.tiktok.com/@/video/6718335390845095173").is_none());
        assert!(
            parse_tiktok_url("https://www.tiktok.com/@.../video/6718335390845095173").is_none()
        );
        assert!(parse_tiktok_url("https://www.tiktok.com/@user/video/not-digits").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@user/video/123").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/@user/photo/abc").is_none());
        assert!(
            parse_tiktok_url("https://www.tiktok.com/@user/video/6718335390845095173/extra")
                .is_none()
        );
        assert!(parse_tiktok_url("https://m.tiktok.com/v/invalid.html").is_none());
        assert!(parse_tiktok_url("https://m.tiktok.com/v/6718335390845095173.php").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/v/6718335390845095173.html").is_none());
        assert!(parse_tiktok_url("https://vm.tiktok.com/").is_none());
        assert!(parse_tiktok_url("https://vm.tiktok.com/ab").is_none());
        assert!(parse_tiktok_url("https://vm.tiktok.com/ZM8abc123/extra").is_none());
        assert!(parse_tiktok_url("https://www.tiktok.com/t/").is_none());
    }

    #[test]
    fn tiktok_title_cleaning_and_sound_filename_stem_handle_hashtags_and_fallbacks() {
        assert_eq!(
            extract_tiktok_handle("https://www.tiktok.com/@simpan.dev/video/7345678901234567890")
                .as_deref(),
            Some("@simpan.dev")
        );
        assert_eq!(
            extract_tiktok_handle("https://vm.tiktok.com/ZM8abc123/"),
            None
        );

        // Menghapus deretan hashtag ekor namun menjaga inti caption.
        assert_eq!(
            format_tiktok_clean_title(
                Some("Resep Kopi Susu Gula Aren #fyp #viral #foryoupage #tiktok"),
                Some("@kopi.nusantara"),
                Some("7345678901234567890"),
            ),
            "Resep Kopi Susu Gula Aren"
        );

        // Caption hanya hashtag tetap dibersihkan agar rapi.
        assert_eq!(
            format_tiktok_clean_title(Some("#akustik #gitar #fyp #viral"), None, None),
            "akustik gitar fyp"
        );

        // Caption kosong / sama dengan ID fallback ke creator + ID.
        assert_eq!(
            format_tiktok_clean_title(
                Some("7345678901234567890"),
                Some("@simpan"),
                Some("7345678901234567890"),
            ),
            "TikTok @simpan (7345678901234567890)"
        );

        // Stem untuk video dan ekstraksi sound publik TikTok.
        assert_eq!(
            build_tiktok_filename_stem(
                Some("Tutorial Edit Cepat #fyp #viral"),
                Some("@kreator"),
                Some("7345678901234567890"),
                false,
            ),
            "@kreator - Tutorial Edit Cepat"
        );
        assert_eq!(
            build_tiktok_filename_stem(
                Some("Backsound Santai Pagi #fyp"),
                Some("@kreator"),
                Some("7345678901234567890"),
                true,
            ),
            "@kreator - Backsound Santai Pagi"
        );
        assert_eq!(
            build_tiktok_filename_stem(
                Some("Gitar Akustik Pagi #fyp"),
                Some("@kreator"),
                Some("7345678901234567890"),
                true,
            ),
            "@kreator - Gitar Akustik Pagi (Sound TikTok)"
        );
    }

    #[test]
    fn tiktok_portrait_video_format_selector_uses_width_and_height_bounds() {
        assert_eq!(
            build_tiktok_video_format_selector(&DownloadQualityPreset::Best).as_deref(),
            Some("bv*+ba/b")
        );
        let p1080 = build_tiktok_video_format_selector(&DownloadQualityPreset::P1080).unwrap();
        assert!(p1080.contains("width<=1080"));
        assert!(p1080.contains("height<=1080"));

        let p720 = build_tiktok_video_format_selector(&DownloadQualityPreset::P720).unwrap();
        assert!(p720.contains("width<=720"));
        assert!(p720.contains("height<=720"));

        assert!(build_tiktok_video_format_selector(&DownloadQualityPreset::AudioMp3).is_none());
    }

    #[test]
    fn tiktok_p480_custom_selector_and_empty_title_filename_stem_fallbacks() {
        let p480 = build_tiktok_video_format_selector(&DownloadQualityPreset::P480).unwrap();
        assert!(p480.contains("width<=480"));
        assert!(p480.contains("height<=480"));

        assert!(build_tiktok_video_format_selector(&DownloadQualityPreset::AudioM4a).is_none());
        assert!(
            build_tiktok_video_format_selector(&DownloadQualityPreset::Custom("137".to_string()))
                .is_none()
        );

        // Judul kosong tanpa handle
        assert_eq!(
            build_tiktok_filename_stem(None, None, None, false),
            "Video Publik TikTok"
        );
        assert_eq!(
            build_tiktok_filename_stem(Some("   "), None, None, true),
            "Video Publik TikTok (Sound TikTok)"
        );

        // Judul kosong dengan handle (handle tidak terduplikasi)
        assert_eq!(
            build_tiktok_filename_stem(None, Some("@simpan"), None, false),
            "Video Publik TikTok @simpan"
        );
        assert_eq!(
            build_tiktok_filename_stem(Some(" "), Some("@simpan"), None, true),
            "Video Publik TikTok @simpan (Sound TikTok)"
        );
    }
}
