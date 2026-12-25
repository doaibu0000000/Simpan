use crate::core::models::{MediaKind, Platform};
use crate::core::platform::{
    host_matches, parse_http_url, path_segments, query_param, ParsedPlatformUrl,
};

const YOUTUBE_VIDEO_ID_LEN: usize = 11;

/// Mem-parsing dan menormalisasi URL publik YouTube:
/// - `youtube.com/watch?v=<id>` (termasuk `www.`, `m.`, `music.`, & parameter `list`)
/// - `youtu.be/<id>` (short link — selalu video tunggal kecuali pengguna memuat playlist)
/// - `youtube.com/shorts/<id>`
/// - `youtube.com/live/<id>`
/// - `youtube.com/embed/<id>` dan `youtube-nocookie.com/embed/<id>`
/// - `youtube.com/playlist?list=<playlist_id>`
/// - `youtube.com/show/VL<playlist_id>` & `youtube.com/browse/VL<playlist_id>` (Serial/Show/Podcast/Course)
/// - `youtube.com/course?list=<playlist_id>` & `youtube.com/podcasts?list=<playlist_id>`
pub fn parse_youtube_url(raw: &str) -> Option<ParsedPlatformUrl> {
    let url = parse_http_url(raw)?;
    let host = url.host_str()?;

    let is_short_domain = host_matches(host, "youtu.be");
    let is_main_domain =
        host_matches(host, "youtube.com") || host_matches(host, "youtube-nocookie.com");

    if !is_short_domain && !is_main_domain {
        return None;
    }

    let original_url = raw.trim().to_string();
    let segments = path_segments(&url);
    let playlist_id = query_param(&url, "list").filter(|id| is_valid_playlist_id(id));

    if is_short_domain {
        let video_id = segments
            .first()
            .copied()
            .filter(|id| is_valid_video_id(id))?;
        let normalized_url = build_watch_url(video_id, playlist_id.as_deref());

        return Some(ParsedPlatformUrl {
            platform: Platform::YouTube,
            original_url,
            normalized_url,
            content_id: Some(video_id.to_string()),
            kind_hint: MediaKind::Video,
            is_short_link: true,
            has_playlist: playlist_id.is_some(),
            playlist_id,
        });
    }

    let first = segments.first().copied()?;
    match first {
        "watch" => {
            let video_id = query_param(&url, "v").filter(|id| is_valid_video_id(id))?;
            let normalized_url = build_watch_url(&video_id, playlist_id.as_deref());

            Some(ParsedPlatformUrl {
                platform: Platform::YouTube,
                original_url,
                normalized_url,
                content_id: Some(video_id),
                kind_hint: MediaKind::Video,
                is_short_link: false,
                has_playlist: playlist_id.is_some(),
                playlist_id,
            })
        }
        "shorts" => {
            let video_id = segments
                .get(1)
                .copied()
                .filter(|id| is_valid_video_id(id))?;
            let normalized_url = format!("https://www.youtube.com/shorts/{video_id}");

            Some(ParsedPlatformUrl {
                platform: Platform::YouTube,
                original_url,
                normalized_url,
                content_id: Some(video_id.to_string()),
                kind_hint: MediaKind::Video,
                is_short_link: false,
                has_playlist: playlist_id.is_some(),
                playlist_id,
            })
        }
        "live" | "embed" | "v" => {
            let video_id = segments
                .get(1)
                .copied()
                .filter(|id| is_valid_video_id(id))?;
            let normalized_url = build_watch_url(video_id, playlist_id.as_deref());

            Some(ParsedPlatformUrl {
                platform: Platform::YouTube,
                original_url,
                normalized_url,
                content_id: Some(video_id.to_string()),
                kind_hint: MediaKind::Video,
                is_short_link: false,
                has_playlist: playlist_id.is_some(),
                playlist_id,
            })
        }
        "playlist" | "course" | "podcasts" => {
            let list_id = playlist_id?;
            let normalized_url = format!("https://www.youtube.com/playlist?list={list_id}");

            Some(ParsedPlatformUrl {
                platform: Platform::YouTube,
                original_url,
                normalized_url,
                content_id: Some(list_id.clone()),
                kind_hint: MediaKind::Playlist,
                is_short_link: false,
                has_playlist: true,
                playlist_id: Some(list_id),
            })
        }
        "show" => {
            // YouTube Show / Serial / Podcast memakai `/show/VL<PLAYLIST_ID>?sbp=...`
            // (prefix `VL` adalah browseId internal YouTube untuk Video List / Playlist).
            if let Some(list_id) = segments
                .get(1)
                .copied()
                .and_then(extract_vl_playlist_id)
                .map(ToString::to_string)
                .or(playlist_id)
            {
                let normalized_url = format!("https://www.youtube.com/playlist?list={list_id}");
                return Some(ParsedPlatformUrl {
                    platform: Platform::YouTube,
                    original_url,
                    normalized_url,
                    content_id: Some(list_id.clone()),
                    kind_hint: MediaKind::Playlist,
                    is_short_link: false,
                    has_playlist: true,
                    playlist_id: Some(list_id),
                });
            }

            let show_id = segments
                .get(1)
                .copied()
                .filter(|id| id.len() >= 6 && is_valid_playlist_id(id))?;
            let normalized_url = format!("https://www.youtube.com/show/{show_id}");
            Some(ParsedPlatformUrl {
                platform: Platform::YouTube,
                original_url,
                normalized_url,
                content_id: Some(show_id.to_string()),
                kind_hint: MediaKind::Playlist,
                is_short_link: false,
                has_playlist: true,
                playlist_id: None,
            })
        }
        "browse" => {
            // Tautan playlist dari YouTube / YouTube Music (`/browse/VL<PLAYLIST_ID>`)
            let list_id = segments
                .get(1)
                .copied()
                .and_then(extract_vl_playlist_id)?
                .to_string();
            let normalized_url = format!("https://www.youtube.com/playlist?list={list_id}");
            Some(ParsedPlatformUrl {
                platform: Platform::YouTube,
                original_url,
                normalized_url,
                content_id: Some(list_id.clone()),
                kind_hint: MediaKind::Playlist,
                is_short_link: false,
                has_playlist: true,
                playlist_id: Some(list_id),
            })
        }
        _ => None,
    }
}

/// Mengekstrak ID playlist murni dari browseId YouTube berawalan `VL`
/// (misalnya `VLPLva4ce7I-goQ6jgMigDCjCrYIOyPn6SKQ` -> `PLva4ce7I-goQ6jgMigDCjCrYIOyPn6SKQ`).
fn extract_vl_playlist_id(segment: &str) -> Option<&str> {
    let stripped = segment.strip_prefix("VL")?;
    if stripped.len() >= 10 && is_valid_playlist_id(stripped) {
        Some(stripped)
    } else {
        None
    }
}

fn build_watch_url(video_id: &str, playlist_id: Option<&str>) -> String {
    match playlist_id {
        Some(list) => format!("https://www.youtube.com/watch?v={video_id}&list={list}"),
        None => format!("https://www.youtube.com/watch?v={video_id}"),
    }
}

fn is_valid_video_id(candidate: &str) -> bool {
    candidate.len() == YOUTUBE_VIDEO_ID_LEN
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_valid_playlist_id(candidate: &str) -> bool {
    candidate.len() >= 2
        && candidate.len() <= 128
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_watch_url_and_strips_tracking_params() {
        let parsed = parse_youtube_url(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s&si=tracking123&feature=share",
        )
        .expect("should parse standard watch URL");

        assert_eq!(parsed.platform, Platform::YouTube);
        assert_eq!(parsed.content_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(
            parsed.normalized_url,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(parsed.kind_hint, MediaKind::Video);
        assert!(!parsed.is_short_link);
        assert!(!parsed.has_playlist);
        assert_eq!(parsed.playlist_id, None);
    }

    #[test]
    fn parses_mobile_and_music_watch_urls_with_playlist_flag() {
        let parsed = parse_youtube_url(
            "https://m.youtube.com/watch?v=jNQXAC9IVRw&list=PL1234567890_abc&index=3",
        )
        .expect("should parse mobile watch URL with playlist");

        assert_eq!(parsed.content_id.as_deref(), Some("jNQXAC9IVRw"));
        assert!(parsed.has_playlist);
        assert_eq!(parsed.playlist_id.as_deref(), Some("PL1234567890_abc"));
        assert_eq!(
            parsed.normalized_url,
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PL1234567890_abc"
        );

        let music = parse_youtube_url("https://music.youtube.com/watch?v=dQw4w9WgXcQ")
            .expect("should parse YouTube Music URL");
        assert_eq!(music.platform, Platform::YouTube);
        assert_eq!(music.content_id.as_deref(), Some("dQw4w9WgXcQ"));
    }

    #[test]
    fn parses_youtu_be_short_link_including_bare_scheme() {
        let parsed = parse_youtube_url("youtu.be/dQw4w9WgXcQ?si=abc123&t=15")
            .expect("should parse short youtu.be link");

        assert_eq!(parsed.platform, Platform::YouTube);
        assert!(parsed.is_short_link);
        assert_eq!(parsed.content_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(
            parsed.normalized_url,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn parses_shorts_live_and_embed_urls() {
        let shorts = parse_youtube_url("https://www.youtube.com/shorts/aqz-KE-bpKQ?feature=share")
            .expect("should parse shorts URL");
        assert_eq!(shorts.content_id.as_deref(), Some("aqz-KE-bpKQ"));
        assert_eq!(
            shorts.normalized_url,
            "https://www.youtube.com/shorts/aqz-KE-bpKQ"
        );

        let live = parse_youtube_url("https://www.youtube.com/live/jfKfPfyJRdk?si=xyz")
            .expect("should parse live URL");
        assert_eq!(live.content_id.as_deref(), Some("jfKfPfyJRdk"));
        assert_eq!(
            live.normalized_url,
            "https://www.youtube.com/watch?v=jfKfPfyJRdk"
        );

        let embed = parse_youtube_url("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ")
            .expect("should parse nocookie embed URL");
        assert_eq!(embed.content_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(
            embed.normalized_url,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn parses_dedicated_playlist_url() {
        let parsed = parse_youtube_url(
            "https://www.youtube.com/playlist?list=PLMC9KNkIncKtPzgY-5rmhvj7fax8fdxoj",
        )
        .expect("should parse playlist URL");

        assert_eq!(parsed.kind_hint, MediaKind::Playlist);
        assert!(parsed.has_playlist);
        assert_eq!(
            parsed.playlist_id.as_deref(),
            Some("PLMC9KNkIncKtPzgY-5rmhvj7fax8fdxoj")
        );
        assert_eq!(
            parsed.normalized_url,
            "https://www.youtube.com/playlist?list=PLMC9KNkIncKtPzgY-5rmhvj7fax8fdxoj"
        );
    }

    #[test]
    fn parses_show_vl_series_and_browse_vl_as_playlist_distinct_from_single_video() {
        let show = parse_youtube_url(
            "https://www.youtube.com/show/VLPLva4ce7I-goQ6jgMigDCjCrYIOyPn6SKQ?sbp=KgtrT3NFbEZrWnkxd0AB",
        )
        .expect("should parse YouTube /show/VL playlist URL");
        assert_eq!(show.platform, Platform::YouTube);
        assert_eq!(show.kind_hint, MediaKind::Playlist);
        assert!(show.has_playlist);
        assert_eq!(
            show.playlist_id.as_deref(),
            Some("PLva4ce7I-goQ6jgMigDCjCrYIOyPn6SKQ")
        );
        assert_eq!(
            show.normalized_url,
            "https://www.youtube.com/playlist?list=PLva4ce7I-goQ6jgMigDCjCrYIOyPn6SKQ"
        );

        let browse =
            parse_youtube_url("https://music.youtube.com/browse/VLOLAK5uy_k1234567890abcdef")
                .expect("should parse YouTube Music /browse/VL playlist URL");
        assert_eq!(browse.kind_hint, MediaKind::Playlist);
        assert_eq!(
            browse.normalized_url,
            "https://www.youtube.com/playlist?list=OLAK5uy_k1234567890abcdef"
        );

        // Video tunggal pendek harus tetap dikenali sebagai Video tunggal (bukan playlist)
        let single =
            parse_youtube_url("https://youtu.be/kOsElFkZy1w").expect("should parse single video");
        assert_eq!(single.kind_hint, MediaKind::Video);
        assert!(!single.has_playlist);
        assert_eq!(single.playlist_id, None);
        assert_eq!(
            single.normalized_url,
            "https://www.youtube.com/watch?v=kOsElFkZy1w"
        );
    }

    #[test]
    fn rejects_non_youtube_and_invalid_youtube_paths() {
        assert!(parse_youtube_url("https://www.tiktok.com/@user/video/123456").is_none());
        assert!(parse_youtube_url("https://notyoutube.com/watch?v=dQw4w9WgXcQ").is_none());
        assert!(parse_youtube_url("https://youtube.com.evil.test/watch?v=dQw4w9WgXcQ").is_none());
        assert!(parse_youtube_url("https://www.youtube.com/watch?v=shortid").is_none());
        assert!(parse_youtube_url("https://www.youtube.com/watch").is_none());
        assert!(parse_youtube_url("https://www.youtube.com/results?search_query=rust").is_none());
        assert!(parse_youtube_url("https://www.youtube.com/playlist").is_none());
        assert!(parse_youtube_url("https://www.youtube.com/show").is_none());
        assert!(parse_youtube_url("https://www.youtube.com/browse/FEwhat_to_watch").is_none());
        assert!(parse_youtube_url("https://youtu.be/").is_none());
    }
}
