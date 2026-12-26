use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;

use crate::core::dependencies::{find_binary_in_path, YT_DLP_BINARY};
use crate::core::engine::metadata::{append_optional_cookie_args, classify_ytdlp_stderr};
use crate::core::engine::EngineError;
use crate::core::http::fetch_text_blocking;
use crate::core::models::{MediaKind, Platform};
use crate::core::platform::youtube::parse_youtube_url;
use crate::core::platform::{detect_platform_url, ParsedPlatformUrl};
use crate::core::storage::settings::validate_proxy_url;

/// Batas waktu default untuk mengambil daftar entri playlist YouTube via `yt-dlp --flat-playlist`.
pub const DEFAULT_PLAYLIST_TIMEOUT: Duration = Duration::from_secs(30);

/// Flag Windows agar child process `yt-dlp` tidak memunculkan jendela konsol sesaat.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Satu item video di dalam playlist YouTube hasil inspeksi `--flat-playlist`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    pub uploader: Option<String>,
    pub duration_seconds: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub index: usize,
    pub is_available: bool,
}

/// Informasi ringkas playlist publik YouTube beserta daftar item yang dapat dipilih pengguna.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistInfo {
    pub id: String,
    pub title: String,
    pub url: String,
    pub uploader: Option<String>,
    pub total_count: usize,
    pub available_count: usize,
    pub entries: Vec<PlaylistEntry>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawYtDlpThumbnail {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    width: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawPlaylistEntry {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    webpage_url: Option<String>,
    #[serde(default)]
    uploader: Option<String>,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    thumbnail: Option<String>,
    #[serde(default)]
    thumbnails: Vec<RawYtDlpThumbnail>,
    #[serde(default)]
    availability: Option<String>,
    #[serde(default)]
    playlist_index: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawPlaylistPayload {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    webpage_url: Option<String>,
    #[serde(default)]
    original_url: Option<String>,
    #[serde(default)]
    uploader: Option<String>,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    entries: Vec<Option<RawPlaylistEntry>>,
}

/// Menyusun URL kanonis playlist YouTube (`https://www.youtube.com/playlist?list=<id>`)
/// dari hasil parser platform. Menolak URL non-YouTube atau URL tanpa parameter `list`.
pub fn resolve_youtube_playlist_url(parsed: &ParsedPlatformUrl) -> Result<String, EngineError> {
    if parsed.platform != Platform::YouTube {
        return Err(EngineError::InvalidOrUnsupportedUrl {
            message:
                "Inspeksi daftar playlist saat ini hanya mendukung tautan playlist YouTube publik."
                    .to_string(),
        });
    }

    if let Some(list_id) = parsed
        .playlist_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(format!("https://www.youtube.com/playlist?list={list_id}"));
    }

    if parsed.kind_hint == MediaKind::Playlist {
        return Ok(parsed.normalized_url.clone());
    }

    Err(EngineError::InvalidOrUnsupportedUrl {
        message: "Tautan YouTube ini tidak memuat parameter playlist (`list=`).".to_string(),
    })
}

/// Merakit argumen CLI aman untuk `yt-dlp --flat-playlist --dump-single-json`.
pub fn build_playlist_args(playlist_url: &str) -> Vec<String> {
    vec![
        "--flat-playlist".to_string(),
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        "--no-color".to_string(),
        "--skip-download".to_string(),
        "--".to_string(),
        playlist_url.trim().to_string(),
    ]
}

/// Merakit argumen CLI aman inspeksi playlist dengan dukungan `--proxy <url>` opsional.
pub fn build_playlist_args_with_proxy(
    playlist_url: &str,
    proxy_url: Option<&str>,
) -> Result<Vec<String>, EngineError> {
    build_playlist_args_with_options(playlist_url, proxy_url, None, None)
}

/// Merakit argumen CLI aman inspeksi playlist dengan dukungan `--proxy` serta cookies opsional.
pub fn build_playlist_args_with_options(
    playlist_url: &str,
    proxy_url: Option<&str>,
    cookies_from_browser: Option<&str>,
    cookies_file: Option<&str>,
) -> Result<Vec<String>, EngineError> {
    let mut args = vec![
        "--flat-playlist".to_string(),
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        "--no-color".to_string(),
        "--skip-download".to_string(),
    ];
    if let Some(raw_proxy) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let valid = validate_proxy_url(raw_proxy)
            .map_err(|message| EngineError::InvalidOrUnsupportedUrl { message })?;
        args.push("--proxy".to_string());
        args.push(valid);
    }
    append_optional_cookie_args(&mut args, cookies_from_browser, cookies_file)?;
    args.push("--".to_string());
    args.push(playlist_url.trim().to_string());
    Ok(args)
}

fn clean_optional(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn is_unavailable_title(title: &str) -> bool {
    let lower = title.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "[deleted video]"
            | "[private video]"
            | "[unavailable video]"
            | "deleted video"
            | "private video"
            | "unavailable video"
    )
}

fn is_unavailable_flag(availability: Option<&str>) -> bool {
    let Some(avail) = availability.map(|s| s.trim().to_ascii_lowercase()) else {
        return false;
    };
    matches!(
        avail.as_str(),
        "private" | "needs_auth" | "subscriber_only" | "premium_only"
    )
}

fn pick_entry_thumbnail(raw: &RawPlaylistEntry) -> Option<String> {
    if let Some(direct) = clean_optional(raw.thumbnail.clone()) {
        return Some(direct);
    }

    raw.thumbnails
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

fn normalize_entry_id_and_url(raw: &RawPlaylistEntry) -> (String, String) {
    let raw_id = clean_optional(raw.id.clone());
    let candidate_url =
        clean_optional(raw.webpage_url.clone()).or_else(|| clean_optional(raw.url.clone()));

    if let Some(id) = raw_id {
        if !id.contains("://") && !id.contains('/') && !id.contains('?') {
            return (id.clone(), format!("https://www.youtube.com/watch?v={id}"));
        }
        if let Some(parsed) = parse_youtube_url(&id) {
            if let Some(vid) = parsed.content_id {
                return (
                    vid.clone(),
                    format!("https://www.youtube.com/watch?v={vid}"),
                );
            }
        }
    }

    if let Some(url_str) = candidate_url {
        if let Some(parsed) = parse_youtube_url(&url_str) {
            if let Some(vid) = parsed.content_id {
                return (
                    vid.clone(),
                    format!("https://www.youtube.com/watch?v={vid}"),
                );
            }
        }

        // Beberapa output `--flat-playlist` mengisi field `url` dengan ID video 11 karakter langsung.
        if url_str.len() == 11
            && url_str
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return (
                url_str.clone(),
                format!("https://www.youtube.com/watch?v={url_str}"),
            );
        }

        return (String::new(), url_str);
    }

    (String::new(), String::new())
}

/// Mem-parsing output JSON dari `yt-dlp --flat-playlist --dump-single-json` menjadi `PlaylistInfo`.
pub fn parse_playlist_json(stdout: &str, fallback_url: &str) -> Result<PlaylistInfo, EngineError> {
    let json_line = stdout
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with('{'))
        .ok_or_else(|| EngineError::InvalidMetadataJson {
            message: "Output JSON playlist dari yt-dlp kosong atau tidak valid.".to_string(),
        })?;

    let raw: RawPlaylistPayload =
        serde_json::from_str(json_line).map_err(|err| EngineError::InvalidMetadataJson {
            message: err.to_string(),
        })?;

    let mut entries = Vec::with_capacity(raw.entries.len());

    for (idx, maybe_entry) in raw.entries.into_iter().enumerate() {
        let fallback_index = idx + 1;
        let Some(entry) = maybe_entry else {
            entries.push(PlaylistEntry {
                id: format!("unavailable-{fallback_index}"),
                title: "[Video tidak tersedia]".to_string(),
                url: String::new(),
                uploader: None,
                duration_seconds: None,
                thumbnail_url: None,
                index: fallback_index,
                is_available: false,
            });
            continue;
        };

        let index = entry
            .playlist_index
            .filter(|i| *i > 0)
            .unwrap_or(fallback_index);
        let (id, normalized_url) = normalize_entry_id_and_url(&entry);
        let raw_title = clean_optional(entry.title.clone());
        let title = raw_title
            .clone()
            .unwrap_or_else(|| format!("Video #{index}"));

        let unavailable_by_title = raw_title
            .as_deref()
            .map(is_unavailable_title)
            .unwrap_or(false);
        let unavailable_by_flag = is_unavailable_flag(entry.availability.as_deref());
        let is_available = !id.is_empty()
            && !normalized_url.is_empty()
            && !unavailable_by_title
            && !unavailable_by_flag;

        let duration_seconds = entry
            .duration
            .filter(|d| d.is_finite() && *d >= 0.0)
            .map(|d| d.round() as u64);
        let uploader = clean_optional(entry.uploader.clone())
            .or_else(|| clean_optional(entry.channel.clone()));
        let thumbnail_url = if is_available {
            pick_entry_thumbnail(&entry)
        } else {
            None
        };

        entries.push(PlaylistEntry {
            id: if id.is_empty() {
                format!("unavailable-{index}")
            } else {
                id
            },
            title,
            url: if is_available {
                normalized_url
            } else {
                String::new()
            },
            uploader,
            duration_seconds,
            thumbnail_url,
            index,
            is_available,
        });
    }

    let playlist_id = clean_optional(raw.id)
        .or_else(|| parse_youtube_url(fallback_url).and_then(|p| p.playlist_id))
        .unwrap_or_else(|| "playlist".to_string());
    let title = clean_optional(raw.title).unwrap_or_else(|| "Playlist YouTube".to_string());
    let url = clean_optional(raw.webpage_url)
        .or_else(|| clean_optional(raw.original_url))
        .unwrap_or_else(|| fallback_url.trim().to_string());
    let uploader = clean_optional(raw.uploader).or_else(|| clean_optional(raw.channel));

    let total_count = entries.len();
    let available_count = entries.iter().filter(|item| item.is_available).count();

    Ok(PlaylistInfo {
        id: playlist_id,
        title,
        url,
        uploader,
        total_count,
        available_count,
        entries,
    })
}

/// Mengambil informasi playlist publik YouTube memakai binary `yt-dlp` sistem.
pub async fn fetch_playlist_info(
    raw_url: &str,
    timeout: Duration,
) -> Result<PlaylistInfo, EngineError> {
    let parsed_url =
        detect_platform_url(raw_url).map_err(|err| EngineError::InvalidOrUnsupportedUrl {
            message: err.message(),
        })?;
    let playlist_url = resolve_youtube_playlist_url(&parsed_url)?;
    let binary = find_binary_in_path(YT_DLP_BINARY).unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));
    fetch_playlist_with_binary(&binary, &playlist_url, timeout).await
}

/// Menjalankan `yt-dlp --flat-playlist --dump-single-json` secara async pada binary tertentu
/// dengan batas timeout dan perlindungan retry `ETXTBSY` di Unix.
pub async fn fetch_playlist_with_binary(
    binary: &Path,
    playlist_url: &str,
    timeout: Duration,
) -> Result<PlaylistInfo, EngineError> {
    fetch_playlist_with_binary_and_proxy(binary, playlist_url, None, timeout).await
}

/// Menjalankan `yt-dlp --flat-playlist --dump-single-json` secara async dengan `proxy_url` opsional.
pub async fn fetch_playlist_with_binary_and_proxy(
    binary: &Path,
    playlist_url: &str,
    proxy_url: Option<&str>,
    timeout: Duration,
) -> Result<PlaylistInfo, EngineError> {
    fetch_playlist_with_binary_full_options(binary, playlist_url, proxy_url, None, None, timeout)
        .await
}

/// Menjalankan `yt-dlp --flat-playlist --dump-single-json` secara async dengan `proxy_url` serta cookies opsional.
pub async fn fetch_playlist_with_binary_full_options(
    binary: &Path,
    playlist_url: &str,
    proxy_url: Option<&str>,
    cookies_from_browser: Option<&str>,
    cookies_file: Option<&str>,
    timeout: Duration,
) -> Result<PlaylistInfo, EngineError> {
    let args = build_playlist_args_with_options(
        playlist_url,
        proxy_url,
        cookies_from_browser,
        cookies_file,
    )?;
    let child = spawn_with_etxtbsy_retry(binary, &args).await?;

    let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(err)) => {
            return Err(EngineError::ProcessFailed {
                stderr: err.to_string(),
            });
        }
        Err(_) => {
            return Err(EngineError::TimedOut {
                timeout_seconds: timeout.as_secs().max(1),
            });
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(classify_ytdlp_stderr(&stderr));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_playlist_json(&stdout, playlist_url)
}

async fn spawn_with_etxtbsy_retry(
    binary: &Path,
    args: &[String],
) -> Result<tokio::process::Child, EngineError> {
    for attempt in 0..5 {
        let mut command = Command::new(binary);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(path_env) = crate::core::dependencies::augmented_process_path() {
            command.env("PATH", path_env);
        }

        #[cfg(windows)]
        {
            command.creation_flags(CREATE_NO_WINDOW);
        }

        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(EngineError::YtDlpNotFound);
            }
            Err(err) if err.raw_os_error() == Some(26) && attempt < 4 => {
                tokio::time::sleep(Duration::from_millis(15 * (attempt + 1) as u64)).await;
            }
            Err(err) => {
                return Err(EngineError::ProcessFailed {
                    stderr: err.to_string(),
                });
            }
        }
    }

    Err(EngineError::ProcessFailed {
        stderr: "Gagal menjalankan proses yt-dlp untuk inspeksi playlist.".to_string(),
    })
}

/// Ekstraksi daftar playlist publik YouTube murni Rust (~200 ms, nol `yt-dlp`)
/// melalui JSON `ytInitialData` pada halaman publik `/playlist?list=...`.
/// Berjalan langsung di Android & mempercepat inspeksi playlist di desktop!
pub async fn fetch_youtube_playlist_fast(
    playlist_url: &str,
    proxy_url: Option<&str>,
) -> Option<PlaylistInfo> {
    let url = playlist_url.trim().to_string();
    let proxy = proxy_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    tokio::task::spawn_blocking(move || {
        let html = fetch_text_blocking(
            &url,
            proxy.as_deref(),
            Duration::from_secs(8),
            4 * 1024 * 1024,
        )
        .ok()?;
        parse_youtube_playlist_html(&html, &url)
    })
    .await
    .ok()
    .flatten()
}

fn extract_yt_initial_data_json(html: &str) -> Option<&str> {
    let markers = [
        "var ytInitialData = ",
        "window[\"ytInitialData\"] = ",
        "ytInitialData = ",
    ];
    for marker in markers {
        if let Some(pos) = html.find(marker) {
            let rest = html[pos + marker.len()..].trim_start();
            if !rest.starts_with('{') {
                continue;
            }
            let bytes = rest.as_bytes();
            let mut depth = 0i32;
            let mut in_str = false;
            let mut escaped = false;
            for (idx, &b) in bytes.iter().enumerate() {
                if in_str {
                    if escaped {
                        escaped = false;
                    } else if b == b'\\' {
                        escaped = true;
                    } else if b == b'"' {
                        in_str = false;
                    }
                    continue;
                }
                match b {
                    b'"' => in_str = true,
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(&rest[..=idx]);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    None
}

fn extract_yt_text(val: &Value) -> Option<String> {
    if let Some(s) = val.get("simpleText").and_then(Value::as_str) {
        let t = s.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(runs) = val.get("runs").and_then(Value::as_array) {
        let joined: String = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .collect();
        let t = joined.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

fn collect_playlist_video_renderers<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
    match node {
        Value::Object(map) => {
            if let Some(v) = map.get("playlistVideoRenderer") {
                out.push(v);
                return;
            }
            for child in map.values() {
                collect_playlist_video_renderers(child, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_playlist_video_renderers(item, out);
            }
        }
        _ => {}
    }
}

/// Mem-parsing HTML halaman playlist YouTube publik (`ytInitialData`) menjadi `PlaylistInfo`.
pub fn parse_youtube_playlist_html(html: &str, playlist_url: &str) -> Option<PlaylistInfo> {
    let json_str = extract_yt_initial_data_json(html)?;
    let root: Value = serde_json::from_str(json_str).ok()?;

    let mut renderers = Vec::new();
    collect_playlist_video_renderers(&root, &mut renderers);
    if renderers.is_empty() {
        return None;
    }

    let playlist_title = root
        .pointer("/metadata/playlistMetadataRenderer/title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            root.pointer("/header/playlistHeaderRenderer/title")
                .and_then(extract_yt_text)
                .as_deref()
                .map(|_| "")
        });
    let resolved_title = playlist_title
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            root.pointer("/header/playlistHeaderRenderer/title")
                .and_then(extract_yt_text)
        })
        .unwrap_or_else(|| "Playlist YouTube".to_string());

    let uploader = root
        .pointer("/header/playlistHeaderRenderer/ownerText")
        .and_then(extract_yt_text);

    let mut entries = Vec::with_capacity(renderers.len());
    for (idx, r) in renderers.into_iter().enumerate() {
        let vid = r
            .get("videoId")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if vid.is_empty() {
            continue;
        }
        let title = r
            .get("title")
            .and_then(extract_yt_text)
            .unwrap_or_else(|| format!("Video #{}", idx + 1));
        if is_unavailable_title(&title) {
            continue;
        }
        let duration_seconds = r
            .get("lengthSeconds")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<u64>().ok());
        let entry_uploader = r.get("shortBylineText").and_then(extract_yt_text);
        let thumbnail_url = r
            .pointer("/thumbnail/thumbnails")
            .and_then(Value::as_array)
            .and_then(|arr| arr.last())
            .and_then(|t| t.get("url"))
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .or_else(|| Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")));

        let index = r
            .get("index")
            .and_then(extract_yt_text)
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&n| n > 0)
            .unwrap_or(idx + 1);

        entries.push(PlaylistEntry {
            id: vid.to_string(),
            title,
            url: format!("https://www.youtube.com/watch?v={vid}"),
            uploader: entry_uploader,
            duration_seconds,
            thumbnail_url,
            index,
            is_available: true,
        });
    }

    if entries.is_empty() {
        return None;
    }

    let playlist_id = parse_youtube_url(playlist_url)
        .and_then(|p| p.playlist_id)
        .unwrap_or_else(|| "playlist".to_string());
    let total_count = entries.len();

    Some(PlaylistInfo {
        id: playlist_id,
        title: resolved_title,
        url: playlist_url.trim().to_string(),
        uploader,
        total_count,
        available_count: total_count,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simpan_playlist_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp playlist test dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_mock_script(dir: &Path, name: &str, unix_body: &str, win_body: &str) -> PathBuf {
        #[cfg(unix)]
        {
            let _ = win_body;
            use std::os::unix::fs::PermissionsExt;

            let file_path = dir.join(name);
            {
                let mut file = fs::File::create(&file_path).expect("create unix mock");
                writeln!(file, "#!/bin/sh").expect("write shebang");
                writeln!(file, "{unix_body}").expect("write unix body");
                file.sync_all().expect("sync unix mock");
            }
            let mut perms = fs::metadata(&file_path).expect("metadata").permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&file_path, perms).expect("chmod +x");
            file_path
        }

        #[cfg(windows)]
        {
            let _ = unix_body;
            let file_path = dir.join(format!("{name}.cmd"));
            {
                let mut file = fs::File::create(&file_path).expect("create win mock");
                writeln!(file, "@echo off").expect("write win header");
                writeln!(file, "{win_body}").expect("write win body");
                file.sync_all().expect("sync win mock");
            }
            file_path
        }
    }

    #[test]
    fn build_playlist_args_uses_flat_playlist_and_safe_terminator() {
        let args = build_playlist_args("  https://www.youtube.com/playlist?list=PLDemo123  ");
        assert_eq!(
            args,
            vec![
                "--flat-playlist",
                "--dump-single-json",
                "--no-warnings",
                "--no-color",
                "--skip-download",
                "--",
                "https://www.youtube.com/playlist?list=PLDemo123",
            ]
        );
    }

    #[test]
    fn resolve_youtube_playlist_url_converts_watch_with_list_and_rejects_others() {
        let watch_with_list =
            detect_platform_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLRustCourse01")
                .expect("parse watch with list");
        assert_eq!(
            resolve_youtube_playlist_url(&watch_with_list).unwrap(),
            "https://www.youtube.com/playlist?list=PLRustCourse01"
        );

        let single_video =
            detect_platform_url("https://youtu.be/dQw4w9WgXcQ").expect("parse single youtube");
        assert!(matches!(
            resolve_youtube_playlist_url(&single_video),
            Err(EngineError::InvalidOrUnsupportedUrl { .. })
        ));

        let tiktok =
            detect_platform_url("https://www.tiktok.com/@creator/video/7345678901234567890")
                .expect("parse tiktok");
        assert!(matches!(
            resolve_youtube_playlist_url(&tiktok),
            Err(EngineError::InvalidOrUnsupportedUrl { .. })
        ));
    }

    #[test]
    fn parse_playlist_json_normalizes_entries_and_flags_unavailable_items() {
        let fixture = r#"
{"id":"PLSimpan2026","title":"Seri Belajar Rust & Tauri v2","uploader":"Simpan Academy","webpage_url":"https://www.youtube.com/playlist?list=PLSimpan2026","entries":[{"id":"dQw4w9WgXcQ","title":"Bagian 1 — Pengenalan Tauri","url":"dQw4w9WgXcQ","uploader":"Simpan Academy","duration":184.4,"thumbnails":[{"url":"https://i.ytimg.com/vi/dQw4w9WgXcQ/default.jpg","width":120},{"url":"https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg","width":480}]},{"id":"deleted0001","title":"[Deleted video]","duration":null},{"id":"private0002","title":"[Private video]","availability":"private"},null,{"id":"jNQXAC9IVRw","title":"Bagian 5 — Async Tokio","channel":"Simpan Dev","duration":612.0,"thumbnail":"https://i.ytimg.com/vi/jNQXAC9IVRw/mqdefault.jpg"}]}
"#;

        let info = parse_playlist_json(
            fixture,
            "https://www.youtube.com/playlist?list=PLSimpan2026",
        )
        .expect("should parse playlist fixture");

        assert_eq!(info.id, "PLSimpan2026");
        assert_eq!(info.title, "Seri Belajar Rust & Tauri v2");
        assert_eq!(info.uploader.as_deref(), Some("Simpan Academy"));
        assert_eq!(info.total_count, 5);
        assert_eq!(info.available_count, 2);
        assert_eq!(info.entries.len(), 5);

        // Entry 1: valid & picks highest width thumbnail
        assert!(info.entries[0].is_available);
        assert_eq!(info.entries[0].index, 1);
        assert_eq!(info.entries[0].id, "dQw4w9WgXcQ");
        assert_eq!(
            info.entries[0].url,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        assert_eq!(info.entries[0].duration_seconds, Some(184));
        assert_eq!(
            info.entries[0].thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg")
        );

        // Entry 2, 3, 4: deleted, private, and null entry marked unavailable
        assert!(!info.entries[1].is_available);
        assert_eq!(info.entries[1].title, "[Deleted video]");
        assert!(!info.entries[2].is_available);
        assert_eq!(info.entries[2].title, "[Private video]");
        assert!(!info.entries[3].is_available);
        assert_eq!(info.entries[3].index, 4);

        // Entry 5: valid with channel fallback & direct thumbnail
        assert!(info.entries[4].is_available);
        assert_eq!(info.entries[4].index, 5);
        assert_eq!(info.entries[4].uploader.as_deref(), Some("Simpan Dev"));
        assert_eq!(
            info.entries[4].url,
            "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        );
        assert_eq!(info.entries[4].duration_seconds, Some(612));
    }

    #[test]
    fn parse_playlist_json_rejects_empty_and_malformed_json() {
        assert!(matches!(
            parse_playlist_json("   ", "https://www.youtube.com/playlist?list=PL123"),
            Err(EngineError::InvalidMetadataJson { .. })
        ));
        assert!(matches!(
            parse_playlist_json("{bad json", "https://www.youtube.com/playlist?list=PL123"),
            Err(EngineError::InvalidMetadataJson { .. })
        ));
    }

    #[tokio::test]
    async fn fetch_playlist_with_binary_parses_mock_script_and_handles_missing_binary() {
        let dir = TempDirGuard::new("mock_ok");
        let fixture_path = dir.path.join("playlist.json");
        fs::write(
            &fixture_path,
            r#"{"id":"PLMock99","title":"Playlist Mock Publik","uploader":"Dev Vis","entries":[{"id":"aqz-KE-bpKQ","title":"Clip 1","duration":95},{"id":"privItem123","title":"[Private video]"}]}"#,
        )
        .expect("write playlist fixture");

        let fixture_str = fixture_path.to_string_lossy().into_owned();
        let mock_bin = write_mock_script(
            &dir.path,
            "mock-ytdlp-playlist",
            &format!("cat '{fixture_str}'"),
            &format!("type \"{fixture_str}\""),
        );

        let info = fetch_playlist_with_binary(
            &mock_bin,
            "https://www.youtube.com/playlist?list=PLMock99",
            Duration::from_secs(5),
        )
        .await
        .expect("mock playlist fetch should succeed");

        assert_eq!(info.id, "PLMock99");
        assert_eq!(info.total_count, 2);
        assert_eq!(info.available_count, 1);
        assert_eq!(
            info.entries[0].url,
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ"
        );
        assert!(!info.entries[1].is_available);

        let missing_err = fetch_playlist_with_binary(
            Path::new("simpan-nonexistent-playlist-binary-9999"),
            "https://www.youtube.com/playlist?list=PLMock99",
            Duration::from_secs(2),
        )
        .await
        .expect_err("missing binary must return YtDlpNotFound");
        assert_eq!(missing_err, EngineError::YtDlpNotFound);
    }

    #[tokio::test]
    async fn parse_playlist_handles_empty_entries_and_binary_maps_private_stderr() {
        let empty_info = parse_playlist_json(
            r#"{"entries":[]}"#,
            "https://www.youtube.com/playlist?list=PLEmpty99",
        )
        .expect("empty playlist JSON should parse cleanly");
        assert_eq!(empty_info.id, "PLEmpty99");
        assert_eq!(empty_info.title, "Playlist YouTube");
        assert_eq!(empty_info.total_count, 0);
        assert_eq!(empty_info.available_count, 0);

        let dir = TempDirGuard::new("mock_private");
        let mock_bin = write_mock_script(
            &dir.path,
            "mock-ytdlp-private-pl",
            "echo 'ERROR: This playlist is private. Sign in to confirm.' >&2\nexit 1",
            "echo ERROR: This playlist is private. Sign in to confirm. 1>&2\r\nexit /b 1",
        );

        let err = fetch_playlist_with_binary(
            &mock_bin,
            "https://www.youtube.com/playlist?list=PLPriv01",
            Duration::from_secs(5),
        )
        .await
        .expect_err("private playlist must fail with PrivateOrAuthRequired");
        assert_eq!(err, EngineError::PrivateOrAuthRequired);
    }

    #[test]
    fn playlist_args_with_proxy_append_validated_proxy_and_reject_unsafe_scheme() {
        let args = build_playlist_args_with_proxy(
            "https://www.youtube.com/playlist?list=PLDemo44",
            Some("socks5://127.0.0.1:1080"),
        )
        .expect("build playlist args with proxy");
        let proxy_idx = args.iter().position(|a| a == "--proxy").expect("--proxy");
        let sep_idx = args.iter().position(|a| a == "--").expect("--");
        assert_eq!(
            args.get(proxy_idx + 1).map(String::as_str),
            Some("socks5://127.0.0.1:1080")
        );
        assert!(proxy_idx < sep_idx);

        assert!(build_playlist_args_with_proxy(
            "https://www.youtube.com/playlist?list=PLDemo44",
            Some("--exec=calc"),
        )
        .is_err());
    }

    #[test]
    fn parse_youtube_playlist_html_extracts_entries_from_yt_initial_data() {
        let data = serde_json::json!({
            "metadata": {
                "playlistMetadataRenderer": { "title": "Kursus Rust Kilat" }
            },
            "header": {
                "playlistHeaderRenderer": {
                    "ownerText": { "simpleText": "Doa Ibu" }
                }
            },
            "contents": {
                "twoColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "playlistVideoListRenderer": {
                                            "contents": [
                                                {
                                                    "playlistVideoRenderer": {
                                                        "videoId": "abc123XYZ01",
                                                        "title": { "runs": [{ "text": "Bab 1: Dasar Rust" }] },
                                                        "lengthSeconds": "305",
                                                        "shortBylineText": { "runs": [{ "text": "Doa Ibu" }] },
                                                        "index": { "simpleText": "1" },
                                                        "thumbnail": { "thumbnails": [{ "url": "https://i.ytimg.com/vi/abc123XYZ01/hqdefault.jpg" }] }
                                                    }
                                                },
                                                {
                                                    "playlistVideoRenderer": {
                                                        "videoId": "def456UVW02",
                                                        "title": { "simpleText": "Bab 2: Async Tokio" },
                                                        "lengthSeconds": "420",
                                                        "index": { "simpleText": "2" }
                                                    }
                                                }
                                            ]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let html =
            format!("<!doctype html><html><script>var ytInitialData = {data};</script></html>");
        let info = parse_youtube_playlist_html(
            &html,
            "https://www.youtube.com/playlist?list=PLRustFast01",
        )
        .expect("ytInitialData playlist must parse cleanly");
        assert_eq!(info.id, "PLRustFast01");
        assert_eq!(info.title, "Kursus Rust Kilat");
        assert_eq!(info.uploader.as_deref(), Some("Doa Ibu"));
        assert_eq!(info.available_count, 2);
        assert_eq!(info.entries[0].id, "abc123XYZ01");
        assert_eq!(info.entries[0].duration_seconds, Some(305));
        assert_eq!(info.entries[1].title, "Bab 2: Async Tokio");
    }
}
