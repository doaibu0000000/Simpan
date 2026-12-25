use crate::core::engine::formats::normalize_formats;
use crate::core::engine::metadata::{RawYtDlpMetadata, RawYtDlpThumbnail};
use crate::core::models::{MediaKind, Platform};
use crate::core::platform::ParsedPlatformUrl;
use serde::{Deserialize, Serialize};

/// Satu klip/item media dalam postingan publik multi-media
/// (Instagram Carousel `/p/...`, Instagram Reels multi-item, atau Threads multi-media).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CarouselMediaItem {
    pub index: usize,
    pub id: String,
    pub title: String,
    pub url: String,
    pub kind: MediaKind,
    pub duration_seconds: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub resolution: Option<String>,
    pub extension: Option<String>,
}

/// Menentukan apakah URL publik dapat memuat lebih dari satu item media dalam satu postingan
/// sehingga inspeksi metadata perlu memakai `--dump-single-json` tanpa `--no-playlist`.
pub fn supports_multi_media_inspection(parsed: &ParsedPlatformUrl) -> bool {
    matches!(parsed.platform, Platform::Instagram | Platform::Threads)
        || parsed.kind_hint == MediaKind::Carousel
}

/// Mengekstrak dan menormalisasi daftar item multi-media (`entries`) dari metadata `yt-dlp`
/// untuk postingan Instagram Reels/Carousel maupun Threads multi-media.
///
/// Mengembalikan `Vec` kosong jika postingan hanya berisi media tunggal.
pub fn normalize_carousel_items(
    raw: &RawYtDlpMetadata,
    parsed_url: &ParsedPlatformUrl,
) -> Vec<CarouselMediaItem> {
    let present_entries: Vec<(usize, &RawYtDlpMetadata)> = raw
        .entries
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| entry.as_ref().map(|item| (idx, item)))
        .collect();

    if present_entries.len() <= 1 {
        return Vec::new();
    }

    let parent_title = non_empty(raw.title.as_deref());
    let platform_label = parsed_url.platform.display_name();

    present_entries
        .into_iter()
        .map(|(idx, entry)| {
            let index = entry.playlist_index.filter(|i| *i > 0).unwrap_or(idx + 1);
            let id = non_empty(Some(entry.id.as_str())).unwrap_or_else(|| {
                format!(
                    "{}-item-{index}",
                    parsed_url.content_id.as_deref().unwrap_or("post")
                )
            });

            let entry_formats = normalize_formats(&entry.formats);
            let best_video = entry_formats.iter().find(|f| !f.is_audio_only);
            let first_format = best_video.or_else(|| entry_formats.first());

            let kind = if !entry_formats.is_empty() && entry_formats.iter().all(|f| f.is_audio_only)
            {
                MediaKind::Audio
            } else {
                MediaKind::Video
            };

            let raw_entry_title = non_empty(entry.title.as_deref());
            let title = match raw_entry_title {
                Some(t) if Some(t.as_str()) != parent_title.as_deref() => t,
                Some(t) => format!("{t} — Klip #{index}"),
                None => match parent_title.as_deref() {
                    Some(pt) => format!("{pt} — Klip #{index}"),
                    None => format!("{platform_label} Klip #{index}"),
                },
            };

            let url = non_empty(entry.webpage_url.as_deref())
                .or_else(|| non_empty(entry.original_url.as_deref()))
                .unwrap_or_else(|| parsed_url.normalized_url.clone());

            let duration_seconds = entry
                .duration
                .filter(|d| d.is_finite() && *d >= 0.0)
                .map(|d| d.round() as u64);

            let thumbnail_url = non_empty(entry.thumbnail.as_deref())
                .or_else(|| pick_best_thumbnail(&entry.thumbnails));

            let resolution = best_video
                .and_then(|f| f.resolution.clone())
                .or_else(|| infer_resolution_from_dims(entry.width, entry.height));

            let extension = first_format
                .map(|f| f.extension.clone())
                .or_else(|| non_empty(entry.ext.as_deref()).map(|e| e.to_ascii_lowercase()));

            CarouselMediaItem {
                index,
                id,
                title,
                url,
                kind,
                duration_seconds,
                thumbnail_url,
                resolution,
                extension,
            }
        })
        .collect()
}

/// Menyiapkan salinan `RawYtDlpMetadata` yang sudah dilengkapi fallback `formats`, `thumbnail`,
/// `uploader`, dan `duration` dari item pertama bila parent carousel `yt-dlp` tidak mengisi field tersebut.
pub fn hydrate_carousel_parent_metadata(raw: &RawYtDlpMetadata) -> RawYtDlpMetadata {
    let first_entry = raw.entries.iter().find_map(|entry| entry.as_ref());
    let Some(first) = first_entry else {
        return raw.clone();
    };

    let mut hydrated = raw.clone();

    if hydrated.formats.is_empty() {
        hydrated.formats = raw
            .entries
            .iter()
            .filter_map(|entry| entry.as_ref())
            .find(|entry| !entry.formats.is_empty())
            .map(|entry| entry.formats.clone())
            .unwrap_or_default();
    }

    if non_empty(hydrated.thumbnail.as_deref()).is_none() {
        hydrated.thumbnail = non_empty(first.thumbnail.as_deref())
            .or_else(|| pick_best_thumbnail(&first.thumbnails));
    }

    if non_empty(hydrated.uploader.as_deref()).is_none()
        && non_empty(hydrated.channel.as_deref()).is_none()
        && non_empty(hydrated.creator.as_deref()).is_none()
    {
        hydrated.uploader = first.uploader.clone();
        hydrated.channel = first.channel.clone();
        hydrated.creator = first.creator.clone();
    }

    if hydrated.duration.is_none() {
        hydrated.duration = first.duration;
    }

    if hydrated.subtitles.is_empty() {
        hydrated.subtitles = first.subtitles.clone();
    }

    if hydrated.automatic_captions.is_empty() {
        hydrated.automatic_captions = first.automatic_captions.clone();
    }

    hydrated
}

fn pick_best_thumbnail(thumbnails: &[RawYtDlpThumbnail]) -> Option<String> {
    thumbnails
        .iter()
        .filter_map(|thumb| {
            let url = thumb
                .url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())?;
            Some((thumb.width.unwrap_or(0), url.to_string()))
        })
        .max_by_key(|(width, _)| *width)
        .map(|(_, url)| url)
}

fn infer_resolution_from_dims(width: Option<u32>, height: Option<u32>) -> Option<String> {
    match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some(format!("{}p", w.min(h))),
        (_, Some(h)) if h > 0 => Some(format!("{h}p")),
        _ => None,
    }
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::metadata::parse_raw_metadata_json;
    use crate::core::platform::detect_platform_url;

    #[test]
    fn supports_multi_media_inspection_flags_instagram_threads_and_carousels() {
        let ig_post =
            detect_platform_url("https://www.instagram.com/p/Cx9AbC12345/").expect("ig post");
        let ig_reel =
            detect_platform_url("https://www.instagram.com/reel/C8xYz12AbCd/").expect("ig reel");
        let threads = detect_platform_url("https://www.threads.com/@simpan/post/CuX_uyAB012")
            .expect("threads");
        let tiktok_photo =
            detect_platform_url("https://www.tiktok.com/@visual/photo/7399123456789012345")
                .expect("tiktok photo");
        let yt_video =
            detect_platform_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").expect("yt video");

        assert!(supports_multi_media_inspection(&ig_post));
        assert!(supports_multi_media_inspection(&ig_reel));
        assert!(supports_multi_media_inspection(&threads));
        assert!(supports_multi_media_inspection(&tiktok_photo));
        assert!(!supports_multi_media_inspection(&yt_video));
    }

    #[test]
    fn normalizes_instagram_carousel_multi_clip_entries_and_hydrates_parent() {
        let fixture = r#"
{"id":"Cx9AbC12345","_type":"playlist","title":"Liburan Bali 2026","uploader":"simpan.travel","webpage_url":"https://www.instagram.com/p/Cx9AbC12345/","entries":[{"id":"clip_1","playlist_index":1,"title":"Liburan Bali 2026","duration":14.6,"width":1080,"height":1920,"ext":"mp4","thumbnail":"https://cdn.example/ig1.jpg","formats":[{"format_id":"v1","ext":"mp4","width":1080,"height":1920,"vcodec":"avc1","acodec":"mp4a"}]},{"id":"clip_2","playlist_index":2,"title":"Pantai Uluwatu","duration":22.1,"thumbnails":[{"url":"https://cdn.example/ig2-sm.jpg","width":320},{"url":"https://cdn.example/ig2-hd.jpg","width":1080}],"formats":[{"format_id":"v2","ext":"mp4","width":720,"height":1280,"vcodec":"avc1","acodec":"mp4a"}]},{"id":"clip_3","playlist_index":3,"duration":9.0,"ext":"mp4","formats":[{"format_id":"v3","ext":"mp4","width":1080,"height":1080,"vcodec":"avc1","acodec":"mp4a"}]}]}
"#;

        let parsed_url =
            detect_platform_url("https://www.instagram.com/p/Cx9AbC12345/").expect("ig post");
        let raw = parse_raw_metadata_json(fixture).expect("parse ig carousel json");
        let items = normalize_carousel_items(&raw, &parsed_url);

        assert_eq!(items.len(), 3);
        assert_eq!(items[0].index, 1);
        assert_eq!(items[0].id, "clip_1");
        assert_eq!(items[0].title, "Liburan Bali 2026 — Klip #1");
        assert_eq!(items[0].duration_seconds, Some(15));
        assert_eq!(items[0].resolution.as_deref(), Some("1080p"));
        assert_eq!(items[0].extension.as_deref(), Some("mp4"));
        assert_eq!(
            items[0].thumbnail_url.as_deref(),
            Some("https://cdn.example/ig1.jpg")
        );

        assert_eq!(items[1].index, 2);
        assert_eq!(items[1].title, "Pantai Uluwatu");
        assert_eq!(items[1].resolution.as_deref(), Some("720p"));
        assert_eq!(
            items[1].thumbnail_url.as_deref(),
            Some("https://cdn.example/ig2-hd.jpg")
        );

        assert_eq!(items[2].index, 3);
        assert_eq!(items[2].title, "Liburan Bali 2026 — Klip #3");

        let hydrated = hydrate_carousel_parent_metadata(&raw);
        assert_eq!(hydrated.formats.len(), 1);
        assert_eq!(
            hydrated.thumbnail.as_deref(),
            Some("https://cdn.example/ig1.jpg")
        );
    }

    #[test]
    fn normalizes_threads_multi_media_post_entries() {
        let fixture = r#"
{"id":"CuX_uyAB012","_type":"playlist","title":"Demo Fitur Baru Simpan","uploader":"@simpan.dev","entries":[{"id":"th_1","title":"Klip UI Dark Mode","duration":18.0,"webpage_url":"https://www.threads.com/@simpan.dev/post/CuX_uyAB012","formats":[{"format_id":"0","ext":"mp4","width":720,"height":1280,"vcodec":"avc1","acodec":"mp4a"}]},{"id":"th_2","title":"Klip UI Light Mode","duration":12.4,"formats":[{"format_id":"0","ext":"mp4","width":1080,"height":1920,"vcodec":"avc1","acodec":"mp4a"}]}]}
"#;

        let parsed_url =
            detect_platform_url("https://www.threads.com/@simpan.dev/post/CuX_uyAB012")
                .expect("threads post");
        let raw = parse_raw_metadata_json(fixture).expect("parse threads json");
        let items = normalize_carousel_items(&raw, &parsed_url);

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].index, 1);
        assert_eq!(items[0].title, "Klip UI Dark Mode");
        assert_eq!(items[0].resolution.as_deref(), Some("720p"));
        assert_eq!(items[1].index, 2);
        assert_eq!(items[1].title, "Klip UI Light Mode");
        assert_eq!(items[1].resolution.as_deref(), Some("1080p"));
        assert_eq!(
            items[1].url,
            "https://www.threads.com/@simpan.dev/post/CuX_uyAB012"
        );
    }

    #[test]
    fn returns_empty_carousel_items_for_single_media_post() {
        let single_fixture = r#"
{"id":"C8xYz12AbCd","title":"Single Reel","duration":20,"formats":[{"format_id":"0","ext":"mp4","width":1080,"height":1920,"vcodec":"avc1","acodec":"mp4a"}]}
"#;
        let parsed_url =
            detect_platform_url("https://www.instagram.com/reel/C8xYz12AbCd/").expect("ig reel");
        let raw = parse_raw_metadata_json(single_fixture).expect("parse single reel");
        assert!(normalize_carousel_items(&raw, &parsed_url).is_empty());
    }

    #[test]
    fn normalizes_audio_only_items_skips_null_entries_and_hydrates_captions() {
        let fixture = r#"
{"id":"CxNull12345","_type":"playlist","entries":[null,{"id":"aud_1","duration":31.2,"uploader":"@sound.ig","formats":[{"format_id":"a1","ext":"m4a","vcodec":"none","acodec":"mp4a","abr":128}],"automatic_captions":{"id":[{"ext":"vtt","name":"Indonesian"}]}},{"id":"vid_2","height":720,"ext":"MP4"}]}
"#;
        let parsed_url =
            detect_platform_url("https://www.instagram.com/p/CxNull12345/").expect("ig post");
        let raw = parse_raw_metadata_json(fixture).expect("parse mixed carousel");

        let items = normalize_carousel_items(&raw, &parsed_url);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].index, 2);
        assert_eq!(items[0].kind, MediaKind::Audio);
        assert_eq!(items[0].title, "Instagram Klip #2");
        assert_eq!(items[0].duration_seconds, Some(31));

        assert_eq!(items[1].index, 3);
        assert_eq!(items[1].kind, MediaKind::Video);
        assert_eq!(items[1].resolution.as_deref(), Some("720p"));
        assert_eq!(items[1].extension.as_deref(), Some("mp4"));

        let hydrated = hydrate_carousel_parent_metadata(&raw);
        assert_eq!(hydrated.uploader.as_deref(), Some("@sound.ig"));
        assert_eq!(hydrated.duration, Some(31.2));
        assert!(hydrated.automatic_captions.contains_key("id"));
    }
}
