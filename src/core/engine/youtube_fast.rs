//! Mesin ekstraksi metadata publik YouTube murni Rust (`ureq` + `serde_json`).
//!
//! Mengambil metadata video publik YouTube (judul, kreator, durasi, thumbnail, seluruh
//! format HTTPS DASH 144p–4K, audio M4A 128/48 kbps, subtitle, dan URL stream langsung)
//! dalam **~100–200 ms** tanpa mem-boot proses Python `yt-dlp.exe` (~1,3 detik cold-start).
//!
//! Selalu memiliki fallback otomatis ke `yt-dlp` jika video membutuhkan cookies/login,
//! berupa livestream, dilindungi pembatasan khusus, atau jika respons API tidak lengkap.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::core::engine::metadata::{RawYtDlpFormat, RawYtDlpMetadata, RawYtDlpSubtitleTrack};
use crate::core::http::build_http_agent;

const YOUTUBE_PLAYER_ENDPOINT: &str =
    "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const YOUTUBE_VISITOR_ENDPOINT: &str = "https://www.youtube.com/sw.js_data";
const VISIONOS_CLIENT_VERSION: &str = "1.02";
const VISIONOS_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const IOS_CLIENT_VERSION: &str = "20.10.4";
const IOS_USER_AGENT: &str =
    "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

/// Masa berlaku cache `visitorData` anonim publik YouTube (30 menit).
const VISITOR_DATA_TTL: Duration = Duration::from_secs(1800);

/// Batas waktu cepat untuk jalur murni Rust agar segera fallback ke `yt-dlp` bila jaringan tersendat.
pub const FAST_YOUTUBE_METADATA_TIMEOUT: Duration = Duration::from_secs(5);

/// Pool koneksi HTTP/1.1 Keep-Alive menuju `www.youtube.com` yang dapat dilepas saat diam
/// agar soket TLS Schannel tidak mengendap memakan RAM.
static SHARED_YOUTUBE_AGENT: Mutex<Option<ureq::Agent>> = Mutex::new(None);

/// Cache `visitorData` anonim publik (tanpa login/cookie) yang dipanaskan sekali saat startup.
static CACHED_VISITOR_DATA: OnceLock<RwLock<Option<(Instant, String)>>> = OnceLock::new();

fn shared_youtube_agent() -> ureq::Agent {
    let mut guard = SHARED_YOUTUBE_AGENT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    guard
        .get_or_insert_with(|| build_http_agent(None, FAST_YOUTUBE_METADATA_TIMEOUT))
        .clone()
}

/// Melepas pool koneksi TLS YouTube yang menganggur saat aplikasi diam.
pub fn release_idle_youtube_pools() {
    if let Ok(mut guard) = SHARED_YOUTUBE_AGENT.lock() {
        *guard = None;
    }
}

fn visitor_data_cache() -> &'static RwLock<Option<(Instant, String)>> {
    CACHED_VISITOR_DATA.get_or_init(|| RwLock::new(None))
}

/// Mengekstrak token `visitorData` anonim publik (`Cg...`) dari respons `sw.js_data` YouTube.
fn extract_visitor_data_from_sw_js_data(body: &str) -> Option<String> {
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i + 24 < bytes.len() {
        if bytes[i] == b'"' && bytes[i + 1] == b'C' && bytes[i + 2] == b'g' {
            let start = i + 1;
            let mut end = start + 2;
            while end < bytes.len() && bytes[end] != b'"' {
                let b = bytes[end];
                if !(b.is_ascii_alphanumeric() || b == b'_' || b == b'%' || b == b'-') {
                    break;
                }
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b'"' && (end - start) >= 22 {
                return Some(body[start..end].to_string());
            }
        }
        i += 1;
    }
    None
}

fn fetch_fresh_visitor_data(agent: &ureq::Agent) -> Option<String> {
    let resp = agent
        .get(YOUTUBE_VISITOR_ENDPOINT)
        .header("User-Agent", VISIONOS_USER_AGENT)
        .call()
        .ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    let body = resp.into_body().read_to_string().ok()?;
    extract_visitor_data_from_sw_js_data(&body)
}

fn get_or_fetch_visitor_data(
    agent: &ureq::Agent,
    use_global_cache: bool,
    force_refresh: bool,
) -> Option<String> {
    if use_global_cache && !force_refresh {
        if let Ok(guard) = visitor_data_cache().read() {
            if let Some((stored_at, ref id)) = *guard {
                if stored_at.elapsed() < VISITOR_DATA_TTL {
                    return Some(id.clone());
                }
            }
        }
    }

    let fresh = fetch_fresh_visitor_data(agent)?;
    if use_global_cache {
        if let Ok(mut guard) = visitor_data_cache().write() {
            *guard = Some((Instant::now(), fresh.clone()));
        }
    }
    Some(fresh)
}

/// Menghangatkan koneksi DNS + TLS menuju `www.youtube.com` sekaligus mengambil `visitorData`
/// anonim publik di latar belakang saat aplikasi dibuka agar inspeksi & unduhan YouTube pertama
/// langsung melesat instan (~90–160 ms, bebas 403, tanpa boot `yt-dlp`).
pub fn prewarm_youtube_connection() {
    let agent = shared_youtube_agent();
    let _ = get_or_fetch_visitor_data(&agent, true, false);
}

/// Mengambil metadata publik YouTube secara langsung dalam murni Rust.
/// Mengembalikan `None` bila tidak tersedia atau tidak lengkap agar pemanggil otomatis fallback ke `yt-dlp`.
pub async fn fetch_youtube_metadata_fast(
    video_id: &str,
    normalized_url: &str,
    proxy_url: Option<&str>,
) -> Option<RawYtDlpMetadata> {
    let vid = video_id.trim().to_string();
    if !is_valid_youtube_video_id(&vid) {
        return None;
    }
    let norm_url = normalized_url.to_string();
    let proxy_owned = proxy_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    tokio::task::spawn_blocking(move || {
        fetch_youtube_metadata_fast_blocking(&vid, &norm_url, proxy_owned.as_deref())
    })
    .await
    .ok()
    .flatten()
}

fn call_visionos_player(
    agent: &ureq::Agent,
    video_id: &str,
    normalized_url: &str,
    visitor_id: &str,
) -> Option<RawYtDlpMetadata> {
    let payload = serde_json::json!({
        "videoId": video_id,
        "context": {
            "client": {
                "clientName": "VISIONOS",
                "clientVersion": VISIONOS_CLIENT_VERSION,
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice17,1",
                "userAgent": VISIONOS_USER_AGENT,
                "osName": "visionOS",
                "osVersion": "26.5.23O471",
                "hl": "en",
                "timeZone": "UTC",
                "utcOffsetMinutes": 0
            }
        },
        "playbackContext": {
            "contentPlaybackContext": {
                "html5Preference": "HTML5_PREF_WANTS"
            }
        },
        "contentCheckOk": true,
        "racyCheckOk": true
    })
    .to_string();

    let response = agent
        .post(YOUTUBE_PLAYER_ENDPOINT)
        .header("User-Agent", VISIONOS_USER_AGENT)
        .header("Content-Type", "application/json")
        .header("X-YouTube-Client-Name", "101")
        .header("X-YouTube-Client-Version", VISIONOS_CLIENT_VERSION)
        .header("X-Goog-Visitor-Id", visitor_id)
        .header("Origin", "https://www.youtube.com")
        .send(payload.as_bytes())
        .ok()?;

    if response.status().as_u16() != 200 {
        return None;
    }

    let body_text = response.into_body().read_to_string().ok()?;
    parse_youtube_player_json_with_options(
        &body_text,
        video_id,
        normalized_url,
        VISIONOS_USER_AGENT,
        true,
    )
}

fn call_ios_player_metadata_only(
    agent: &ureq::Agent,
    video_id: &str,
    normalized_url: &str,
) -> Option<RawYtDlpMetadata> {
    let payload = serde_json::json!({
        "videoId": video_id,
        "context": {
            "client": {
                "clientName": "IOS",
                "clientVersion": IOS_CLIENT_VERSION,
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "id",
                "gl": "ID"
            }
        },
        "contentCheckOk": true,
        "racyCheckOk": true
    })
    .to_string();

    let response = agent
        .post(YOUTUBE_PLAYER_ENDPOINT)
        .header("User-Agent", IOS_USER_AGENT)
        .header("Content-Type", "application/json")
        .header("X-YouTube-Client-Name", "5")
        .header("X-YouTube-Client-Version", IOS_CLIENT_VERSION)
        .send(payload.as_bytes())
        .ok()?;

    if response.status().as_u16() != 200 {
        return None;
    }

    let body_text = response.into_body().read_to_string().ok()?;
    parse_youtube_player_json_with_options(
        &body_text,
        video_id,
        normalized_url,
        IOS_USER_AGENT,
        false,
    )
}

fn fetch_youtube_metadata_fast_blocking(
    video_id: &str,
    normalized_url: &str,
    proxy_url: Option<&str>,
) -> Option<RawYtDlpMetadata> {
    let (agent, use_global_cache) = match proxy_url {
        Some(p) => (
            build_http_agent(Some(p), FAST_YOUTUBE_METADATA_TIMEOUT),
            false,
        ),
        None => (shared_youtube_agent(), true),
    };
    let agent = &agent;

    // Jalur utama: klien `VISIONOS 1.02` + `visitorData` anonim (~90–160 ms, mengembalikan
    // metadata lengkap + URL HTTPS DASH bebas 403 sampai byte terakhir untuk unduhan paralel 16-worker!)
    if let Some(visitor_id) = get_or_fetch_visitor_data(agent, use_global_cache, false) {
        if let Some(meta) = call_visionos_player(agent, video_id, normalized_url, &visitor_id) {
            return Some(meta);
        }
        // Bila visitorData cache kedaluwarsa, segarkan 1 kali lalu coba ulang
        if use_global_cache {
            if let Some(refreshed) = get_or_fetch_visitor_data(agent, true, true) {
                if let Some(meta) =
                    call_visionos_player(agent, video_id, normalized_url, &refreshed)
                {
                    return Some(meta);
                }
            }
        }
    }

    // Cadangan sekunder: klien `IOS` khusus metadata (url: None -> hidrasi latar belakang `yt-dlp`)
    call_ios_player_metadata_only(agent, video_id, normalized_url)
}

fn is_valid_youtube_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerResponse {
    playability_status: Option<PlayabilityStatus>,
    video_details: Option<VideoDetails>,
    streaming_data: Option<StreamingData>,
    captions: Option<CaptionsWrapper>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayabilityStatus {
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoDetails {
    video_id: Option<String>,
    title: Option<String>,
    length_seconds: Option<String>,
    author: Option<String>,
    is_live_content: Option<bool>,
    thumbnail: Option<ThumbnailList>,
}

#[derive(Debug, Deserialize)]
struct ThumbnailList {
    #[serde(default)]
    thumbnails: Vec<PlayerThumbnail>,
}

#[derive(Debug, Deserialize)]
struct PlayerThumbnail {
    url: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StreamingData {
    #[serde(default)]
    formats: Vec<PlayerFormat>,
    #[serde(default)]
    adaptive_formats: Vec<PlayerFormat>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerFormat {
    itag: Option<u32>,
    url: Option<String>,
    mime_type: Option<String>,
    bitrate: Option<u64>,
    average_bitrate: Option<u64>,
    width: Option<u32>,
    height: Option<u32>,
    content_length: Option<String>,
    fps: Option<f64>,
    quality_label: Option<String>,
    is_drc: Option<bool>,
    audio_track: Option<AudioTrackMeta>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioTrackMeta {
    audio_is_default: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptionsWrapper {
    player_captions_tracklist_renderer: Option<CaptionsRenderer>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptionsRenderer {
    #[serde(default)]
    caption_tracks: Vec<PlayerCaptionTrack>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayerCaptionTrack {
    language_code: Option<String>,
    kind: Option<String>,
    name: Option<CaptionText>,
    base_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptionText {
    simple_text: Option<String>,
    #[serde(default)]
    runs: Vec<CaptionRun>,
}

#[derive(Debug, Deserialize)]
struct CaptionRun {
    text: Option<String>,
}

/// Mem-parsing respons JSON `/youtubei/v1/player` menjadi `RawYtDlpMetadata`
/// yang 100% kompatibel dengan `normalize_media_info` dan `build_structured_quality_catalog`.
pub fn parse_youtube_player_json(
    json: &str,
    fallback_video_id: &str,
    normalized_url: &str,
) -> Option<RawYtDlpMetadata> {
    parse_youtube_player_json_with_options(
        json,
        fallback_video_id,
        normalized_url,
        VISIONOS_USER_AGENT,
        true,
    )
}

fn parse_youtube_player_json_with_options(
    json: &str,
    fallback_video_id: &str,
    normalized_url: &str,
    user_agent: &str,
    include_stream_urls: bool,
) -> Option<RawYtDlpMetadata> {
    let parsed: PlayerResponse = serde_json::from_str(json).ok()?;

    // Hanya terima video publik dengan status OK (bukan LOGIN_REQUIRED / UNPLAYABLE / ERROR)
    let status = parsed.playability_status?.status?;
    if !status.eq_ignore_ascii_case("OK") {
        return None;
    }

    let details = parsed.video_details?;
    // Biarkan `yt-dlp` menangani siaran langsung
    if details.is_live_content == Some(true) {
        return None;
    }

    let streaming = parsed.streaming_data?;

    let mut base_headers = HashMap::new();
    base_headers.insert("User-Agent".to_string(), user_agent.to_string());

    // Periksa apakah terdapat trek audio default eksplisit (untuk menyaring sulih suara otomatis non-default)
    let has_explicit_default_audio = streaming.adaptive_formats.iter().any(|f| {
        f.audio_track
            .as_ref()
            .and_then(|t| t.audio_is_default)
            .unwrap_or(false)
    });

    let mut formats = Vec::new();
    let mut has_direct_video = false;
    let mut has_direct_audio = false;

    for raw_fmt in streaming
        .formats
        .into_iter()
        .chain(streaming.adaptive_formats)
    {
        let Some(itag) = raw_fmt.itag else {
            continue;
        };
        let Some(url) = raw_fmt
            .url
            .as_deref()
            .map(str::trim)
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .map(ToString::to_string)
        else {
            continue;
        };
        let Some(mime) = raw_fmt.mime_type.as_deref() else {
            continue;
        };

        let (ext, vcodec, acodec) = parse_mime_and_codecs(mime)?;
        let is_audio_only = vcodec == "none" && acodec != "none";

        // Saring trek audio sulih suara (dubbed) non-default agar audio utama asli yang dipilih
        if is_audio_only && has_explicit_default_audio {
            if let Some(track) = &raw_fmt.audio_track {
                if track.audio_is_default == Some(false) {
                    continue;
                }
            }
        }

        let is_drc =
            raw_fmt.is_drc == Some(true) || url.contains("drc%3D1") || url.contains("drc=1");
        let format_id = if is_drc {
            format!("{itag}-drc")
        } else {
            itag.to_string()
        };

        let filesize = raw_fmt
            .content_length
            .as_deref()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|&b| b > 0);

        let bitrate_kbps = raw_fmt
            .average_bitrate
            .or(raw_fmt.bitrate)
            .filter(|&b| b > 0)
            .map(|b| (b as f64) / 1000.0);

        if vcodec != "none" {
            has_direct_video = true;
        }
        if acodec != "none" {
            has_direct_audio = true;
        }

        formats.push(RawYtDlpFormat {
            format_id,
            ext: Some(ext),
            protocol: Some("https".to_string()),
            format_note: raw_fmt.quality_label,
            resolution: match (raw_fmt.width, raw_fmt.height) {
                (Some(w), Some(h)) if w > 0 && h > 0 => Some(format!("{w}x{h}")),
                _ if is_audio_only => Some("audio only".to_string()),
                _ => None,
            },
            width: raw_fmt.width,
            height: raw_fmt.height,
            fps: raw_fmt.fps,
            vcodec: Some(vcodec),
            acodec: Some(acodec),
            filesize,
            filesize_approx: None,
            tbr: bitrate_kbps,
            abr: if is_audio_only { bitrate_kbps } else { None },
            vbr: if !is_audio_only { bitrate_kbps } else { None },
            url: if include_stream_urls { Some(url) } else { None },
            http_headers: base_headers.clone(),
        });
    }

    // Harus memiliki minimal video & audio (atau video valid) agar tidak menampilkan daftar pincang
    if formats.is_empty() || (!has_direct_video && !has_direct_audio) {
        return None;
    }

    let mut subtitles: HashMap<String, Vec<RawYtDlpSubtitleTrack>> = HashMap::new();
    let mut automatic_captions: HashMap<String, Vec<RawYtDlpSubtitleTrack>> = HashMap::new();

    if let Some(tracks) = parsed
        .captions
        .and_then(|c| c.player_captions_tracklist_renderer)
        .map(|r| r.caption_tracks)
    {
        for tr in tracks {
            let Some(lang) = tr
                .language_code
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
            else {
                continue;
            };
            let label = tr.name.and_then(|n| {
                n.simple_text
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        let joined: String = n.runs.into_iter().filter_map(|r| r.text).collect();
                        let t = joined.trim().to_string();
                        (!t.is_empty()).then_some(t)
                    })
            });
            let entry = RawYtDlpSubtitleTrack {
                ext: Some("vtt".to_string()),
                name: label,
                url: tr.base_url,
            };
            if tr.kind.as_deref() == Some("asr") {
                automatic_captions.entry(lang).or_default().push(entry);
            } else {
                subtitles.entry(lang).or_default().push(entry);
            }
        }
    }

    let best_thumb = details.thumbnail.and_then(|t| {
        t.thumbnails
            .into_iter()
            .filter(|th| th.url.as_deref().is_some_and(|u| !u.trim().is_empty()))
            .max_by_key(|th| u64::from(th.width.unwrap_or(0)) * u64::from(th.height.unwrap_or(0)))
            .and_then(|th| th.url)
    });

    let duration = details
        .length_seconds
        .as_deref()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d >= 0.0);

    let id = details
        .video_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_video_id.to_string());

    Some(RawYtDlpMetadata {
        id,
        title: details.title,
        description: None,
        webpage_url: Some(normalized_url.to_string()),
        original_url: Some(normalized_url.to_string()),
        uploader: details.author.clone(),
        uploader_id: None,
        channel: details.author,
        creator: None,
        duration,
        thumbnail: best_thumb,
        thumbnails: Vec::new(),
        ext: None,
        width: None,
        height: None,
        playlist_index: None,
        extractor: Some("youtube".to_string()),
        extractor_key: Some("Youtube".to_string()),
        is_live: Some(false),
        entry_type: None,
        formats,
        entries: Vec::new(),
        subtitles,
        automatic_captions,
    })
}

/// Mem-parsing string `mimeType` YouTube (mis. `video/mp4; codecs="avc1.64002A"` atau
/// `audio/mp4; codecs="mp4a.40.2"` atau `video/mp4; codecs="avc1.42001E, mp4a.40.2"`)
/// menjadi `(extension, vcodec, acodec)`.
fn parse_mime_and_codecs(mime: &str) -> Option<(String, String, String)> {
    let lower = mime.trim().to_ascii_lowercase();
    let media_part = lower.split(';').next()?.trim();
    let is_video = media_part.starts_with("video/");
    let is_audio = media_part.starts_with("audio/");
    if !is_video && !is_audio {
        return None;
    }

    let subtype = media_part.split('/').nth(1)?.trim();
    let ext = match (is_audio, subtype) {
        (true, "mp4") => "m4a",
        (true, "webm") => "webm",
        (false, "mp4") => "mp4",
        (false, "webm") => "webm",
        (false, "3gpp") => "3gp",
        (_, other) => other,
    }
    .to_string();

    // Ekstrak daftar codec di dalam `codecs="..."`
    let raw_codecs: Vec<String> = mime
        .split_once("codecs=\"")
        .and_then(|(_, rest)| rest.split_once('"').map(|(inner, _)| inner))
        .map(|inner| {
            inner
                .split(',')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect()
        })
        .unwrap_or_default();

    if is_audio {
        let acodec = raw_codecs
            .into_iter()
            .next()
            .unwrap_or_else(|| "mp4a".to_string());
        return Some((ext, "none".to_string(), acodec));
    }

    match raw_codecs.len() {
        0 => Some((ext, "avc1".to_string(), "none".to_string())),
        1 => Some((ext, raw_codecs[0].clone(), "none".to_string())),
        _ => Some((ext, raw_codecs[0].clone(), raw_codecs[1].clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::formats::{build_structured_quality_catalog, normalize_media_info};
    use crate::core::platform::detect_platform_url;

    #[test]
    fn parses_youtube_player_json_into_clean_structured_catalog_with_direct_plans() {
        let sample = r#"{
            "playabilityStatus": { "status": "OK" },
            "videoDetails": {
                "videoId": "vv1iZFaOoXA",
                "title": "Space X versi china",
                "lengthSeconds": "33",
                "author": "FAKTABU",
                "isLiveContent": false,
                "thumbnail": {
                    "thumbnails": [
                        { "url": "https://i.ytimg.com/vi/vv1iZFaOoXA/hqdefault.jpg", "width": 480, "height": 360 },
                        { "url": "https://i.ytimg.com/vi/vv1iZFaOoXA/sddefault.jpg", "width": 640, "height": 480 }
                    ]
                }
            },
            "streamingData": {
                "formats": [],
                "adaptiveFormats": [
                    {
                        "itag": 299,
                        "url": "https://rr1.googlevideo.com/videoplayback?id=299",
                        "mimeType": "video/mp4; codecs=\"avc1.64002A\"",
                        "bitrate": 5779137,
                        "averageBitrate": 4725421,
                        "width": 1080,
                        "height": 1920,
                        "contentLength": "19560881",
                        "fps": 60,
                        "qualityLabel": "1080p60"
                    },
                    {
                        "itag": 298,
                        "url": "https://rr1.googlevideo.com/videoplayback?id=298",
                        "mimeType": "video/mp4; codecs=\"avc1.4D4020\"",
                        "averageBitrate": 2786611,
                        "width": 720,
                        "height": 1280,
                        "contentLength": "11535178",
                        "fps": 60,
                        "qualityLabel": "720p60"
                    },
                    {
                        "itag": 140,
                        "url": "https://rr1.googlevideo.com/videoplayback?id=140-default",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "averageBitrate": 129671,
                        "contentLength": "539338",
                        "audioTrack": { "audioIsDefault": true }
                    },
                    {
                        "itag": 140,
                        "url": "https://rr1.googlevideo.com/videoplayback?id=140-dub",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "averageBitrate": 129671,
                        "contentLength": "537836",
                        "audioTrack": { "audioIsDefault": false }
                    },
                    {
                        "itag": 139,
                        "url": "https://rr1.googlevideo.com/videoplayback?id=139",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.5\"",
                        "averageBitrate": 48984,
                        "contentLength": "204163",
                        "audioTrack": { "audioIsDefault": true }
                    }
                ]
            },
            "captions": {
                "playerCaptionsTracklistRenderer": {
                    "captionTracks": [
                        { "languageCode": "id", "kind": "asr", "name": { "simpleText": "Indonesia (otomatis)" } },
                        { "languageCode": "en", "name": { "runs": [{ "text": "English" }] } }
                    ]
                }
            }
        }"#;

        let parsed_url = detect_platform_url("https://youtube.com/shorts/vv1iZFaOoXA").unwrap();
        let raw = parse_youtube_player_json(sample, "vv1iZFaOoXA", &parsed_url.normalized_url)
            .expect("valid player JSON must parse");

        let media = normalize_media_info(&raw, &parsed_url);
        assert_eq!(media.title, "Space X versi china");
        assert_eq!(media.uploader.as_deref(), Some("FAKTABU"));
        assert_eq!(media.duration_seconds, Some(33));
        assert_eq!(
            media.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/vv1iZFaOoXA/sddefault.jpg")
        );

        let catalog = build_structured_quality_catalog(&media);
        assert_eq!(catalog.videos.len(), 2);
        assert_eq!(catalog.videos[0].resolution_label, "1080p");
        assert_eq!(
            catalog.videos[0].quality_tag.as_deref(),
            Some("Full HD · 60fps")
        );
        assert!(
            catalog.videos[0].direct_plan.is_some(),
            "VISIONOS 1.02 player JSON must populate ready-to-download FastDownloadPlan"
        );
        assert_eq!(
            extract_visitor_data_from_sw_js_data(
                r#")]}'[["CgtGb2dvaEh5d2VUcyi2uLjZBjIKCgJJRBIEGgAgSg%3D%3D"]]"#
            )
            .as_deref(),
            Some("CgtGb2dvaEh5d2VUcyi2uLjZBjIKCgJJRBIEGgAgSg%3D%3D")
        );
        assert_eq!(catalog.audios.len(), 3);
        assert_eq!(catalog.audios[0].bitrate_label, "128 kbps");
        assert_eq!(catalog.audios[1].bitrate_label, "48 kbps");
        assert_eq!(catalog.audios[2].format_label, "MP3");
        assert_eq!(catalog.primary_subtitles.len(), 2);
        assert_eq!(catalog.primary_subtitles[0].lang, "en");
        assert!(!catalog.primary_subtitles[0].is_auto_generated);
    }

    #[test]
    fn rejects_unplayable_or_live_youtube_responses_so_ytdlp_fallback_runs() {
        let login_req = r#"{"playabilityStatus":{"status":"LOGIN_REQUIRED"}}"#;
        assert!(parse_youtube_player_json(
            login_req,
            "vv1iZFaOoXA",
            "https://youtu.be/vv1iZFaOoXA"
        )
        .is_none());

        let live = r#"{"playabilityStatus":{"status":"OK"},"videoDetails":{"videoId":"vv1iZFaOoXA","isLiveContent":true},"streamingData":{"formats":[]}}"#;
        assert!(
            parse_youtube_player_json(live, "vv1iZFaOoXA", "https://youtu.be/vv1iZFaOoXA")
                .is_none()
        );
    }

    #[tokio::test]
    #[ignore = "benchmark inspeksi YouTube murni Rust vs yt-dlp"]
    async fn live_benchmark_youtube_inspection_rust_vs_ytdlp() {
        use crate::core::dependencies::{find_binary_in_path, YT_DLP_BINARY};
        use crate::core::engine::metadata::DEFAULT_METADATA_TIMEOUT;
        use crate::core::service::fetch_media_info_with_binary_full_options;
        use std::time::Instant;

        let url = "https://youtube.com/shorts/vv1iZFaOoXA";
        let ytdlp = find_binary_in_path(YT_DLP_BINARY).expect("yt-dlp");

        // Prewarm TLS seperti saat aplikasi dibuka
        let _ = tokio::task::spawn_blocking(prewarm_youtube_connection).await;

        let t0 = Instant::now();
        let fast = fetch_youtube_metadata_fast("vv1iZFaOoXA", url, None)
            .await
            .expect("fast YouTube Rust path must succeed");
        let fast_ms = t0.elapsed().as_millis();

        let t1 = Instant::now();
        let slow = fetch_media_info_with_binary_full_options(
            &ytdlp,
            url,
            None,
            None,
            None,
            DEFAULT_METADATA_TIMEOUT,
        )
        .await;
        let slow_ms = t1.elapsed().as_millis();
        assert!(slow.ok);

        println!(
            "INSPECTION BENCHMARK (vv1iZFaOoXA): PURE RUST = {} ms ({} formats) vs YT-DLP = {} ms (Speedup: {:.1}x)",
            fast_ms,
            fast.formats.len(),
            slow_ms,
            slow_ms as f64 / fast_ms.max(1) as f64
        );
    }
}
