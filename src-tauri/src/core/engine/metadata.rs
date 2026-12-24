use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::core::dependencies::{find_binary_in_path, YT_DLP_BINARY};
use crate::core::engine::EngineError;
use crate::core::platform::detect_platform_url;
use crate::core::storage::settings::validate_proxy_url;

/// Batas waktu default untuk menjalankan `yt-dlp --dump-json`.
pub const DEFAULT_METADATA_TIMEOUT: Duration = Duration::from_secs(30);

/// Flag Windows agar child process `yt-dlp` tidak memunculkan jendela konsol sesaat.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Representasi mentah satu entri format video/audio dari output JSON `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RawYtDlpFormat {
    #[serde(default)]
    pub format_id: String,
    #[serde(default)]
    pub ext: Option<String>,
    #[serde(default)]
    pub format_note: Option<String>,
    #[serde(default)]
    pub resolution: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub vcodec: Option<String>,
    #[serde(default)]
    pub acodec: Option<String>,
    #[serde(default)]
    pub filesize: Option<u64>,
    #[serde(default)]
    pub filesize_approx: Option<u64>,
    #[serde(default)]
    pub tbr: Option<f64>,
    #[serde(default)]
    pub abr: Option<f64>,
    #[serde(default)]
    pub vbr: Option<f64>,
}

/// Representasi mentah satu track subtitle dari `subtitles` / `automatic_captions` `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RawYtDlpSubtitleTrack {
    #[serde(default)]
    pub ext: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

/// Representasi mentah satu thumbnail pada output JSON `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RawYtDlpThumbnail {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

/// Representasi mentah metadata publik yang dikembalikan oleh `yt-dlp --dump-json` / `--dump-single-json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RawYtDlpMetadata {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub webpage_url: Option<String>,
    #[serde(default)]
    pub original_url: Option<String>,
    #[serde(default)]
    pub uploader: Option<String>,
    #[serde(default)]
    pub uploader_id: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub creator: Option<String>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub thumbnails: Vec<RawYtDlpThumbnail>,
    #[serde(default)]
    pub ext: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub playlist_index: Option<usize>,
    #[serde(default)]
    pub extractor: Option<String>,
    #[serde(default)]
    pub extractor_key: Option<String>,
    #[serde(default)]
    pub is_live: Option<bool>,
    #[serde(rename = "_type", default)]
    pub entry_type: Option<String>,
    #[serde(default)]
    pub formats: Vec<RawYtDlpFormat>,
    #[serde(default)]
    pub entries: Vec<Option<RawYtDlpMetadata>>,
    #[serde(default)]
    pub subtitles: HashMap<String, Vec<RawYtDlpSubtitleTrack>>,
    #[serde(default)]
    pub automatic_captions: HashMap<String, Vec<RawYtDlpSubtitleTrack>>,
}

/// Menyusun argumen aman untuk `yt-dlp --dump-json` (tanpa bypass DRM/auth dan
/// menggunakan separator `--` agar URL tidak pernah ditafsirkan sebagai flag CLI).
pub fn build_metadata_args(url: &str) -> Vec<String> {
    vec![
        "--dump-json".to_string(),
        "--no-playlist".to_string(),
        "--skip-download".to_string(),
        "--no-warnings".to_string(),
        "--no-color".to_string(),
        "--".to_string(),
        url.trim().to_string(),
    ]
}

/// Menyusun argumen aman `yt-dlp --dump-json` dengan dukungan `--proxy <url>` opsional.
pub fn build_metadata_args_with_proxy(
    url: &str,
    proxy_url: Option<&str>,
) -> Result<Vec<String>, EngineError> {
    let mut args = vec![
        "--dump-json".to_string(),
        "--no-playlist".to_string(),
        "--skip-download".to_string(),
        "--no-warnings".to_string(),
        "--no-color".to_string(),
    ];
    append_optional_proxy_arg(&mut args, proxy_url)?;
    args.push("--".to_string());
    args.push(url.trim().to_string());
    Ok(args)
}

/// Menyusun argumen aman untuk inspeksi postingan multi-media (Instagram Carousel & Threads)
/// memakai `--dump-single-json` tanpa `--no-playlist` agar seluruh klip dalam `entries` terdeteksi.
pub fn build_multi_media_metadata_args(url: &str) -> Vec<String> {
    vec![
        "--dump-single-json".to_string(),
        "--skip-download".to_string(),
        "--no-warnings".to_string(),
        "--no-color".to_string(),
        "--".to_string(),
        url.trim().to_string(),
    ]
}

/// Menyusun argumen aman inspeksi multi-media dengan dukungan `--proxy <url>` opsional.
pub fn build_multi_media_metadata_args_with_proxy(
    url: &str,
    proxy_url: Option<&str>,
) -> Result<Vec<String>, EngineError> {
    let mut args = vec![
        "--dump-single-json".to_string(),
        "--skip-download".to_string(),
        "--no-warnings".to_string(),
        "--no-color".to_string(),
    ];
    append_optional_proxy_arg(&mut args, proxy_url)?;
    args.push("--".to_string());
    args.push(url.trim().to_string());
    Ok(args)
}

fn append_optional_proxy_arg(
    args: &mut Vec<String>,
    proxy_url: Option<&str>,
) -> Result<(), EngineError> {
    if let Some(raw_proxy) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let valid = validate_proxy_url(raw_proxy)
            .map_err(|message| EngineError::InvalidOrUnsupportedUrl { message })?;
        args.push("--proxy".to_string());
        args.push(valid);
    }
    Ok(())
}

/// Memetakan pesan error `stderr` dari `yt-dlp` menjadi kategori `EngineError` terstruktur.
pub fn classify_ytdlp_stderr(stderr: &str) -> EngineError {
    let trimmed = stderr.trim();
    let lower = trimmed.to_ascii_lowercase();

    if lower.contains("drm protected")
        || lower.contains("drm-protected")
        || lower.contains("widevine")
        || lower.contains("fairplay")
        || lower.contains("playready")
        || lower.contains("this video is drm")
    {
        return EngineError::DrmProtected;
    }

    if lower.contains("private video")
        || lower.contains("this video is private")
        || lower.contains("login required")
        || lower.contains("sign in to confirm")
        || lower.contains("members-only")
        || lower.contains("only available to members")
        || lower.contains("authentication required")
        || lower.contains("use --cookies")
        || lower.contains("logged-in")
    {
        return EngineError::PrivateOrAuthRequired;
    }

    if lower.contains("not available in your country")
        || lower.contains("geo-restricted")
        || lower.contains("geo restricted")
        || lower.contains("uploader has not made this video available")
    {
        return EngineError::GeoRestricted;
    }

    if lower.contains("http error 429")
        || lower.contains("too many requests")
        || lower.contains("rate-limit")
        || lower.contains("rate limit")
    {
        return EngineError::RateLimited;
    }

    if lower.contains("video unavailable")
        || lower.contains("has been removed")
        || lower.contains("been deleted")
        || lower.contains("http error 404")
        || lower.contains("account associated with this video has been terminated")
        || lower.contains("no video could be found")
    {
        return EngineError::MediaUnavailable;
    }

    if lower.contains("unsupported url") || lower.contains("is not a valid url") {
        return EngineError::InvalidOrUnsupportedUrl {
            message: "Tautan tidak dikenali atau tidak didukung oleh yt-dlp.".to_string(),
        };
    }

    let first_meaningful_line = trimmed
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(trimmed);

    let truncated = if first_meaningful_line.len() > 240 {
        format!("{}...", &first_meaningful_line[..240])
    } else {
        first_meaningful_line.to_string()
    };

    EngineError::ProcessFailed { stderr: truncated }
}

/// Mem-parsing output stdout JSON dari `yt-dlp --dump-json` / `--dump-single-json`.
/// Mendukung satu objek JSON (termasuk objek carousel dengan array `entries`)
/// maupun beberapa baris JSON (NDJSON) yang otomatis dirangkum ke dalam `entries`.
pub fn parse_raw_metadata_json(stdout: &str) -> Result<RawYtDlpMetadata, EngineError> {
    let json_lines: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('{'))
        .collect();

    if json_lines.is_empty() {
        return Err(EngineError::InvalidMetadataJson {
            message: "Output JSON dari yt-dlp kosong atau tidak valid.".to_string(),
        });
    }

    if json_lines.len() == 1 {
        return serde_json::from_str::<RawYtDlpMetadata>(json_lines[0]).map_err(|err| {
            EngineError::InvalidMetadataJson {
                message: err.to_string(),
            }
        });
    }

    let mut parsed_entries = Vec::with_capacity(json_lines.len());
    for line in json_lines {
        let entry = serde_json::from_str::<RawYtDlpMetadata>(line).map_err(|err| {
            EngineError::InvalidMetadataJson {
                message: err.to_string(),
            }
        })?;
        parsed_entries.push(Some(entry));
    }

    let first = parsed_entries
        .first()
        .and_then(|item| item.as_ref())
        .cloned()
        .unwrap_or_default();

    Ok(RawYtDlpMetadata {
        id: first.id,
        title: first.title,
        webpage_url: first.webpage_url,
        original_url: first.original_url,
        uploader: first.uploader,
        channel: first.channel,
        creator: first.creator,
        duration: first.duration,
        thumbnail: first.thumbnail,
        thumbnails: first.thumbnails,
        entry_type: Some("playlist".to_string()),
        formats: first.formats,
        entries: parsed_entries,
        subtitles: first.subtitles,
        automatic_captions: first.automatic_captions,
        ..Default::default()
    })
}

/// Mengambil metadata media publik menggunakan binary `yt-dlp` yang terdeteksi di sistem.
pub async fn fetch_raw_metadata(
    raw_url: &str,
    timeout: Duration,
) -> Result<RawYtDlpMetadata, EngineError> {
    let parsed_url = detect_platform_url(raw_url).map_err(|err| {
        EngineError::InvalidOrUnsupportedUrl {
            message: err.message(),
        }
    })?;

    let binary_path = find_binary_in_path(YT_DLP_BINARY).unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));
    fetch_raw_metadata_with_binary(&binary_path, &parsed_url.normalized_url, timeout).await
}

/// Menjalankan `yt-dlp --dump-json` pada binary tertentu secara async dengan timeout bersih.
pub async fn fetch_raw_metadata_with_binary(
    binary: &Path,
    url: &str,
    timeout: Duration,
) -> Result<RawYtDlpMetadata, EngineError> {
    fetch_raw_metadata_with_binary_mode(binary, url, false, timeout).await
}

/// Menjalankan inspeksi metadata `yt-dlp` secara async. Ketika `allow_multi_media` bernilai `true`
/// (untuk Instagram Carousel / Threads multi-media), memakai `--dump-single-json` tanpa `--no-playlist`
/// agar seluruh klip dalam postingan terdeteksi.
pub async fn fetch_raw_metadata_with_binary_mode(
    binary: &Path,
    url: &str,
    allow_multi_media: bool,
    timeout: Duration,
) -> Result<RawYtDlpMetadata, EngineError> {
    fetch_raw_metadata_with_binary_options(binary, url, allow_multi_media, None, timeout).await
}

/// Menjalankan inspeksi metadata `yt-dlp` secara async dengan dukungan `proxy_url` opsional.
pub async fn fetch_raw_metadata_with_binary_options(
    binary: &Path,
    url: &str,
    allow_multi_media: bool,
    proxy_url: Option<&str>,
    timeout: Duration,
) -> Result<RawYtDlpMetadata, EngineError> {
    let args = if allow_multi_media {
        build_multi_media_metadata_args_with_proxy(url, proxy_url)?
    } else {
        build_metadata_args_with_proxy(url, proxy_url)?
    };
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
    parse_raw_metadata_json(&stdout)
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
        stderr: "Gagal menjalankan proses yt-dlp.".to_string(),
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
                "simpan_meta_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp dir");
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
    fn build_metadata_args_includes_safe_flags_and_option_terminator() {
        let args = build_metadata_args("  https://www.youtube.com/watch?v=dQw4w9WgXcQ  ");
        assert_eq!(
            args,
            vec![
                "--dump-json",
                "--no-playlist",
                "--skip-download",
                "--no-warnings",
                "--no-color",
                "--",
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            ]
        );
    }

    #[test]
    fn classify_ytdlp_stderr_detects_drm_private_geo_unavailable_and_ratelimit() {
        assert_eq!(
            classify_ytdlp_stderr("ERROR: [youtube] abc: This video is DRM protected"),
            EngineError::DrmProtected
        );
        assert_eq!(
            classify_ytdlp_stderr("ERROR: [youtube] Private video. Sign in if you've been granted access"),
            EngineError::PrivateOrAuthRequired
        );
        assert_eq!(
            classify_ytdlp_stderr("ERROR: Sign in to confirm you're not a bot. Use --cookies"),
            EngineError::PrivateOrAuthRequired
        );
        assert_eq!(
            classify_ytdlp_stderr("ERROR: The uploader has not made this video available in your country"),
            EngineError::GeoRestricted
        );
        assert_eq!(
            classify_ytdlp_stderr("ERROR: [tiktok] HTTP Error 429: Too Many Requests"),
            EngineError::RateLimited
        );
        assert_eq!(
            classify_ytdlp_stderr("ERROR: [youtube] Video unavailable. This video has been removed"),
            EngineError::MediaUnavailable
        );
        assert!(matches!(
            classify_ytdlp_stderr("ERROR: Unsupported URL: https://example.com/123"),
            EngineError::InvalidOrUnsupportedUrl { .. }
        ));
    }

    #[test]
    fn classify_ytdlp_stderr_falls_back_to_last_line_and_truncates_long_messages() {
        let multiline = "WARNING: transient glitch\nERROR: unexpected network reset\n   \n";
        assert_eq!(
            classify_ytdlp_stderr(multiline),
            EngineError::ProcessFailed {
                stderr: "ERROR: unexpected network reset".to_string(),
            }
        );

        assert_eq!(
            classify_ytdlp_stderr("   \n  "),
            EngineError::ProcessFailed {
                stderr: String::new(),
            }
        );

        let long_line = format!("ERROR: {}", "a".repeat(300));
        match classify_ytdlp_stderr(&long_line) {
            EngineError::ProcessFailed { stderr } => {
                assert_eq!(stderr.len(), 243);
                assert!(stderr.ends_with("..."));
                assert!(stderr.starts_with("ERROR: aaaa"));
            }
            other => panic!("expected ProcessFailed, got {other:?}"),
        }
    }

    #[test]
    fn engine_error_user_messages_and_serialization_cover_all_variants() {
        let cases = [
            (EngineError::YtDlpNotFound, "yt-dlp"),
            (
                EngineError::InvalidOrUnsupportedUrl {
                    message: "Tautan tidak didukung".to_string(),
                },
                "Tautan tidak didukung",
            ),
            (EngineError::DrmProtected, "DRM"),
            (EngineError::PrivateOrAuthRequired, "privat"),
            (EngineError::GeoRestricted, "wilayah"),
            (EngineError::MediaUnavailable, "tidak tersedia"),
            (EngineError::RateLimited, "429"),
            (EngineError::TimedOut { timeout_seconds: 30 }, "30 detik"),
            (
                EngineError::ProcessFailed {
                    stderr: String::new(),
                },
                "Gagal mengambil informasi media",
            ),
            (
                EngineError::ProcessFailed {
                    stderr: "connection reset".to_string(),
                },
                "connection reset",
            ),
            (
                EngineError::InvalidMetadataJson {
                    message: "unexpected EOF".to_string(),
                },
                "unexpected EOF",
            ),
        ];

        for (error, expected_fragment) in cases {
            let msg = error.user_message();
            assert!(
                msg.contains(expected_fragment),
                "expected '{msg}' to contain '{expected_fragment}'"
            );

            let serialized = serde_json::to_string(&error).expect("serialize EngineError");
            assert!(serialized.contains("\"code\":"));
        }
    }

    #[test]
    fn parse_raw_metadata_json_parses_formats_subtitles_and_optional_fields() {
        let fixture = r#"
{"id":"dQw4w9WgXcQ","title":"Demo Public Clip","uploader":"Simpan Channel","duration":125.5,"thumbnail":"https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg","extractor_key":"Youtube","formats":[{"format_id":"137","ext":"mp4","format_note":"1080p","width":1920,"height":1080,"fps":30.0,"vcodec":"avc1","acodec":"none","filesize":12345678},{"format_id":"140","ext":"m4a","format_note":"medium","vcodec":"none","acodec":"mp4a","abr":128.0,"filesize_approx":2345678}],"subtitles":{"id":[{"ext":"vtt","name":"Indonesian"}]},"automatic_captions":{"en":[{"ext":"vtt","name":"English"}]}}
"#;

        let parsed = parse_raw_metadata_json(fixture).expect("should parse metadata JSON");
        assert_eq!(parsed.id, "dQw4w9WgXcQ");
        assert_eq!(parsed.title.as_deref(), Some("Demo Public Clip"));
        assert_eq!(parsed.uploader.as_deref(), Some("Simpan Channel"));
        assert_eq!(parsed.duration, Some(125.5));
        assert_eq!(parsed.formats.len(), 2);
        assert_eq!(parsed.formats[0].format_id, "137");
        assert_eq!(parsed.formats[0].height, Some(1080));
        assert_eq!(parsed.formats[1].vcodec.as_deref(), Some("none"));
        assert!(parsed.subtitles.contains_key("id"));
        assert!(parsed.automatic_captions.contains_key("en"));
    }

    #[test]
    fn parse_raw_metadata_json_rejects_empty_and_invalid_json() {
        assert!(matches!(
            parse_raw_metadata_json("   \n  "),
            Err(EngineError::InvalidMetadataJson { .. })
        ));
        assert!(matches!(
            parse_raw_metadata_json("{invalid json"),
            Err(EngineError::InvalidMetadataJson { .. })
        ));
    }

    #[tokio::test]
    async fn fetch_raw_metadata_with_binary_parses_mock_ytdlp_json_output() {
        let dir = TempDirGuard::new("ok");
        let json_path = dir.path.join("sample.json");
        fs::write(
            &json_path,
            r#"{"id":"vid123","title":"Mock Public Video","uploader":"Dev Vis","duration":42,"formats":[{"format_id":"22","ext":"mp4","height":720,"vcodec":"avc1","acodec":"mp4a"}]}"#,
        )
        .expect("write json fixture");

        let json_path_str = json_path.to_string_lossy().into_owned();
        let mock_bin = write_mock_script(
            &dir.path,
            "mock-ytdlp-ok",
            &format!("cat '{json_path_str}'"),
            &format!("type \"{json_path_str}\""),
        );

        let meta = fetch_raw_metadata_with_binary(
            &mock_bin,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Duration::from_secs(5),
        )
        .await
        .expect("should parse mock yt-dlp output");

        assert_eq!(meta.id, "vid123");
        assert_eq!(meta.title.as_deref(), Some("Mock Public Video"));
        assert_eq!(meta.uploader.as_deref(), Some("Dev Vis"));
        assert_eq!(meta.formats.len(), 1);
    }

    #[tokio::test]
    async fn fetch_raw_metadata_with_binary_maps_drm_stderr_error() {
        let dir = TempDirGuard::new("drm");
        let mock_bin = write_mock_script(
            &dir.path,
            "mock-ytdlp-drm",
            "echo 'ERROR: This video is DRM protected' >&2\nexit 1",
            "echo ERROR: This video is DRM protected 1>&2\r\nexit /b 1",
        );

        let err = fetch_raw_metadata_with_binary(
            &mock_bin,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Duration::from_secs(5),
        )
        .await
        .expect_err("DRM content must return EngineError::DrmProtected");

        assert_eq!(err, EngineError::DrmProtected);
        assert!(err.user_message().contains("DRM"));
    }

    #[tokio::test]
    async fn fetch_raw_metadata_with_binary_enforces_timeout() {
        let dir = TempDirGuard::new("timeout");
        let mock_bin = write_mock_script(
            &dir.path,
            "mock-ytdlp-slow",
            "sleep 5",
            "ping -n 6 127.0.0.1 >nul",
        );

        let err = fetch_raw_metadata_with_binary(
            &mock_bin,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Duration::from_millis(150),
        )
        .await
        .expect_err("slow process should time out");

        assert!(matches!(err, EngineError::TimedOut { .. }));
    }

    #[tokio::test]
    async fn fetch_raw_metadata_with_missing_binary_returns_not_found() {
        let err = fetch_raw_metadata_with_binary(
            Path::new("simpan-nonexistent-ytdlp-binary-99999"),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Duration::from_secs(2),
        )
        .await
        .expect_err("missing binary must return YtDlpNotFound");

        assert_eq!(err, EngineError::YtDlpNotFound);
    }

    #[test]
    fn build_multi_media_metadata_args_uses_dump_single_json_without_no_playlist() {
        let args = build_multi_media_metadata_args("  https://www.instagram.com/p/Cx9AbC12345/  ");
        assert_eq!(
            args,
            vec![
                "--dump-single-json",
                "--skip-download",
                "--no-warnings",
                "--no-color",
                "--",
                "https://www.instagram.com/p/Cx9AbC12345/",
            ]
        );
        assert!(!args.contains(&"--no-playlist".to_string()));
    }

    #[test]
    fn parse_raw_metadata_json_wraps_ndjson_lines_into_entries() {
        let ndjson = concat!(
            r#"{"id":"clip1","title":"Clip 1","duration":10}"#,
            "\n",
            r#"{"id":"clip2","title":"Clip 2","duration":20}"#,
            "\n"
        );
        let parsed = parse_raw_metadata_json(ndjson).expect("parse ndjson multi-media");
        assert_eq!(parsed.entry_type.as_deref(), Some("playlist"));
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].as_ref().unwrap().id, "clip1");
        assert_eq!(parsed.entries[1].as_ref().unwrap().id, "clip2");
    }

    #[test]
    fn metadata_args_with_proxy_append_validated_proxy_before_separator() {
        let args = build_metadata_args_with_proxy(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Some("http://127.0.0.1:8080"),
        )
        .expect("build metadata args with proxy");
        let proxy_idx = args.iter().position(|a| a == "--proxy").expect("--proxy");
        let sep_idx = args.iter().position(|a| a == "--").expect("--");
        assert_eq!(args.get(proxy_idx + 1).map(String::as_str), Some("http://127.0.0.1:8080"));
        assert!(proxy_idx < sep_idx);

        let multi = build_multi_media_metadata_args_with_proxy(
            "https://www.instagram.com/p/Cx9AbC12345/",
            Some("socks5h://127.0.0.1:9050"),
        )
        .expect("build multi-media args with proxy");
        assert!(multi.contains(&"--proxy".to_string()));
        assert!(multi.contains(&"socks5h://127.0.0.1:9050".to_string()));

        assert!(build_metadata_args_with_proxy(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Some("ftp://127.0.0.1:21"),
        )
        .is_err());
    }
}
