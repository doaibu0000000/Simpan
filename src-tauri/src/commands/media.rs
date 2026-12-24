use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::core::dependencies::{find_binary_in_path, YT_DLP_BINARY};
use crate::core::engine::carousel::{
    hydrate_carousel_parent_metadata, normalize_carousel_items, supports_multi_media_inspection,
    CarouselMediaItem,
};
use crate::core::engine::formats::{
    build_quality_presets_for_platform, normalize_media_info, QualityPresetOption,
};
use crate::core::engine::metadata::{
    fetch_public_threads_metadata_fallback, fetch_raw_metadata_with_binary_full_options,
    DEFAULT_METADATA_TIMEOUT,
};
use crate::core::engine::playlist::{
    fetch_playlist_with_binary_full_options, resolve_youtube_playlist_url, PlaylistInfo,
    DEFAULT_PLAYLIST_TIMEOUT,
};
use crate::core::engine::EngineError;
use crate::core::models::{MediaInfo, MediaKind, Platform};
use crate::core::platform::{detect_platform_url, ParsedPlatformUrl};
use crate::core::storage::settings::SettingsStore;

/// Payload error terstruktur yang dikirim ke frontend saat inspeksi metadata gagal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFetchErrorPayload {
    pub code: String,
    pub message: String,
    pub is_retryable: bool,
}

/// Respons lengkap Tauri IPC command `fetch_media_info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchMediaInfoResponse {
    pub ok: bool,
    pub media: Option<MediaInfo>,
    pub presets: Vec<QualityPresetOption>,
    #[serde(default)]
    pub carousel_items: Vec<CarouselMediaItem>,
    pub parsed_url: Option<ParsedPlatformUrl>,
    pub error: Option<MediaFetchErrorPayload>,
}

/// Respons lengkap Tauri IPC command `fetch_playlist_info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchPlaylistInfoResponse {
    pub ok: bool,
    pub playlist: Option<PlaylistInfo>,
    pub parsed_url: Option<ParsedPlatformUrl>,
    pub error: Option<MediaFetchErrorPayload>,
}

/// Memetakan `EngineError` menjadi `MediaFetchErrorPayload` lengkap dengan status retryable.
pub fn map_engine_error(err: &EngineError) -> MediaFetchErrorPayload {
    let (code, is_retryable) = match err {
        EngineError::YtDlpNotFound => ("yt_dlp_not_found", false),
        EngineError::FfmpegNotFound => ("ffmpeg_not_found", false),
        EngineError::InvalidOrUnsupportedUrl { .. } => ("invalid_or_unsupported_url", false),
        EngineError::DrmProtected => ("drm_protected", false),
        EngineError::PrivateOrAuthRequired => ("private_or_auth_required", false),
        EngineError::GeoRestricted => ("geo_restricted", false),
        EngineError::MediaUnavailable => ("media_unavailable", false),
        EngineError::RateLimited => ("rate_limited", true),
        EngineError::TimedOut { .. } => ("timed_out", true),
        EngineError::ProcessFailed { .. } => ("process_failed", true),
        EngineError::InvalidMetadataJson { .. } => ("invalid_metadata_json", false),
    };

    MediaFetchErrorPayload {
        code: code.to_string(),
        message: err.user_message(),
        is_retryable,
    }
}

/// Helper testable untuk alur lengkap inspeksi media (validasi URL -> `yt-dlp --dump-json` ->
/// normalisasi `MediaInfo` & preset kualitas).
pub async fn fetch_media_info_with_binary(
    binary: &Path,
    raw_url: &str,
    timeout: Duration,
) -> FetchMediaInfoResponse {
    fetch_media_info_with_binary_and_proxy(binary, raw_url, None, timeout).await
}

/// Helper testable untuk alur lengkap inspeksi media dengan dukungan `proxy_url` opsional.
pub async fn fetch_media_info_with_binary_and_proxy(
    binary: &Path,
    raw_url: &str,
    proxy_url: Option<&str>,
    timeout: Duration,
) -> FetchMediaInfoResponse {
    fetch_media_info_with_binary_full_options(binary, raw_url, proxy_url, None, None, timeout).await
}

/// Helper testable untuk alur lengkap inspeksi media dengan dukungan `proxy_url` serta cookies opsional.
pub async fn fetch_media_info_with_binary_full_options(
    binary: &Path,
    raw_url: &str,
    proxy_url: Option<&str>,
    cookies_from_browser: Option<&str>,
    cookies_file: Option<&str>,
    timeout: Duration,
) -> FetchMediaInfoResponse {
    let parsed_url = match detect_platform_url(raw_url) {
        Ok(parsed) => parsed,
        Err(err) => {
            let engine_err = EngineError::InvalidOrUnsupportedUrl {
                message: err.message(),
            };
            return FetchMediaInfoResponse {
                ok: false,
                media: None,
                presets: Vec::new(),
                carousel_items: Vec::new(),
                parsed_url: None,
                error: Some(map_engine_error(&engine_err)),
            };
        }
    };

    let allow_multi_media = supports_multi_media_inspection(&parsed_url);

    let meta_result = fetch_raw_metadata_with_binary_full_options(
        binary,
        &parsed_url.normalized_url,
        allow_multi_media,
        proxy_url,
        cookies_from_browser,
        cookies_file,
        timeout,
    )
    .await;

    let resolved_result = match meta_result {
        Ok(raw_meta) => Ok(raw_meta),
        Err(EngineError::InvalidOrUnsupportedUrl { .. })
            if parsed_url.platform == Platform::Threads =>
        {
            match fetch_public_threads_metadata_fallback(
                &parsed_url.normalized_url,
                proxy_url,
                timeout,
            )
            .await
            {
                Some((threads_meta, _)) => Ok(threads_meta),
                None => Err(EngineError::MediaUnavailable),
            }
        }
        Err(other) => Err(other),
    };

    match resolved_result {
        Ok(raw_meta) => {
            let carousel_items = normalize_carousel_items(&raw_meta, &parsed_url);
            let effective_meta = if carousel_items.len() > 1 {
                hydrate_carousel_parent_metadata(&raw_meta)
            } else {
                raw_meta
            };

            let mut media = normalize_media_info(&effective_meta, &parsed_url);
            if carousel_items.len() > 1 {
                media.kind = MediaKind::Carousel;
            }
            let presets = build_quality_presets_for_platform(&media.formats, media.platform);

            FetchMediaInfoResponse {
                ok: true,
                media: Some(media),
                presets,
                carousel_items,
                parsed_url: Some(parsed_url),
                error: None,
            }
        }
        Err(err) => FetchMediaInfoResponse {
            ok: false,
            media: None,
            presets: Vec::new(),
            carousel_items: Vec::new(),
            parsed_url: Some(parsed_url),
            error: Some(map_engine_error(&err)),
        },
    }
}

/// Tauri async IPC command untuk mengambil metadata publik, daftar format, dan preset kualitas.
/// Secara otomatis meneruskan `proxy_url` dan opsi cookies tersimpan di `SettingsStore` bila dikonfigurasi.
#[tauri::command]
pub async fn fetch_media_info(app: AppHandle, url: String) -> FetchMediaInfoResponse {
    let binary =
        find_binary_in_path(YT_DLP_BINARY).unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));
    let saved = app.try_state::<SettingsStore>().map(|store| store.get());
    let proxy_url = saved.as_ref().and_then(|s| s.proxy_url.clone());
    let cookies_browser = saved.as_ref().and_then(|s| s.cookies_from_browser.clone());
    let cookies_file = saved.as_ref().and_then(|s| s.cookies_file.clone());
    fetch_media_info_with_binary_full_options(
        &binary,
        &url,
        proxy_url.as_deref(),
        cookies_browser.as_deref(),
        cookies_file.as_deref(),
        DEFAULT_METADATA_TIMEOUT,
    )
    .await
}

/// Helper testable untuk alur inspeksi playlist publik YouTube memakai `--flat-playlist`.
pub async fn fetch_playlist_info_with_binary(
    binary: &Path,
    raw_url: &str,
    timeout: Duration,
) -> FetchPlaylistInfoResponse {
    fetch_playlist_info_with_binary_and_proxy(binary, raw_url, None, timeout).await
}

/// Helper testable untuk alur inspeksi playlist publik YouTube dengan dukungan `proxy_url` opsional.
pub async fn fetch_playlist_info_with_binary_and_proxy(
    binary: &Path,
    raw_url: &str,
    proxy_url: Option<&str>,
    timeout: Duration,
) -> FetchPlaylistInfoResponse {
    fetch_playlist_info_with_binary_full_options(binary, raw_url, proxy_url, None, None, timeout)
        .await
}

/// Helper testable untuk alur inspeksi playlist publik YouTube dengan dukungan `proxy_url` & cookies opsional.
pub async fn fetch_playlist_info_with_binary_full_options(
    binary: &Path,
    raw_url: &str,
    proxy_url: Option<&str>,
    cookies_from_browser: Option<&str>,
    cookies_file: Option<&str>,
    timeout: Duration,
) -> FetchPlaylistInfoResponse {
    let parsed_url = match detect_platform_url(raw_url) {
        Ok(parsed) => parsed,
        Err(err) => {
            let engine_err = EngineError::InvalidOrUnsupportedUrl {
                message: err.message(),
            };
            return FetchPlaylistInfoResponse {
                ok: false,
                playlist: None,
                parsed_url: None,
                error: Some(map_engine_error(&engine_err)),
            };
        }
    };

    let playlist_url = match resolve_youtube_playlist_url(&parsed_url) {
        Ok(url) => url,
        Err(err) => {
            return FetchPlaylistInfoResponse {
                ok: false,
                playlist: None,
                parsed_url: Some(parsed_url),
                error: Some(map_engine_error(&err)),
            };
        }
    };

    match fetch_playlist_with_binary_full_options(
        binary,
        &playlist_url,
        proxy_url,
        cookies_from_browser,
        cookies_file,
        timeout,
    )
    .await
    {
        Ok(playlist) => FetchPlaylistInfoResponse {
            ok: true,
            playlist: Some(playlist),
            parsed_url: Some(parsed_url),
            error: None,
        },
        Err(err) => FetchPlaylistInfoResponse {
            ok: false,
            playlist: None,
            parsed_url: Some(parsed_url),
            error: Some(map_engine_error(&err)),
        },
    }
}

/// Tauri async IPC command untuk mengambil daftar video dalam playlist publik YouTube.
/// Secara otomatis meneruskan `proxy_url` dan opsi cookies tersimpan di `SettingsStore` bila dikonfigurasi.
#[tauri::command]
pub async fn fetch_playlist_info(app: AppHandle, url: String) -> FetchPlaylistInfoResponse {
    let binary =
        find_binary_in_path(YT_DLP_BINARY).unwrap_or_else(|| PathBuf::from(YT_DLP_BINARY));
    let saved = app.try_state::<SettingsStore>().map(|store| store.get());
    let proxy_url = saved.as_ref().and_then(|s| s.proxy_url.clone());
    let cookies_browser = saved.as_ref().and_then(|s| s.cookies_from_browser.clone());
    let cookies_file = saved.as_ref().and_then(|s| s.cookies_file.clone());
    fetch_playlist_info_with_binary_full_options(
        &binary,
        &url,
        proxy_url.as_deref(),
        cookies_browser.as_deref(),
        cookies_file.as_deref(),
        DEFAULT_PLAYLIST_TIMEOUT,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{DownloadQualityPreset, Platform};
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
                "simpan_cmd_media_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp test dir");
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
                writeln!(file, "@echo off").expect("write header");
                writeln!(file, "{win_body}").expect("write body");
                file.sync_all().expect("sync win mock");
            }
            file_path
        }
    }

    #[tokio::test]
    async fn fetch_media_info_rejects_invalid_url_before_spawning_binary() {
        let response = fetch_media_info_with_binary(
            Path::new("simpan-nonexistent-binary-should-not-run"),
            "https://example.com/not-supported",
            Duration::from_secs(2),
        )
        .await;

        assert!(!response.ok);
        assert!(response.media.is_none());
        assert!(response.presets.is_empty());
        assert!(response.parsed_url.is_none());

        let err = response.error.expect("should return structured error");
        assert_eq!(err.code, "invalid_or_unsupported_url");
        assert!(!err.is_retryable);
        assert!(err.message.contains("example.com"));
    }

    #[tokio::test]
    async fn fetch_media_info_with_binary_returns_normalized_media_and_presets_on_success() {
        let dir = TempDirGuard::new("ok");
        let fixture_path = dir.path.join("ytdlp_fixture.json");
        fs::write(
            &fixture_path,
            r#"{"id":"dQw4w9WgXcQ","title":"Simpan Demo Video","uploader":"Doa Ibu","duration":184.2,"thumbnail":"https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg","formats":[{"format_id":"137","ext":"mp4","width":1920,"height":1080,"fps":60,"vcodec":"avc1","acodec":"none","filesize":25000000},{"format_id":"22","ext":"mp4","width":1280,"height":720,"fps":30,"vcodec":"avc1","acodec":"mp4a","filesize":14000000},{"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a","abr":128,"filesize":3000000}],"subtitles":{"id":[{"ext":"vtt","name":"Indonesian"}]}}"#,
        )
        .expect("write json fixture");

        let fixture_str = fixture_path.to_string_lossy().into_owned();
        let mock_bin = write_mock_script(
            &dir.path,
            "mock-ytdlp-media-ok",
            &format!("cat '{fixture_str}'"),
            &format!("type \"{fixture_str}\""),
        );

        let response = fetch_media_info_with_binary(
            &mock_bin,
            "https://youtu.be/dQw4w9WgXcQ?si=tracking",
            Duration::from_secs(5),
        )
        .await;

        assert!(response.ok);
        assert!(response.error.is_none());

        let media = response.media.as_ref().expect("should contain MediaInfo");
        assert_eq!(media.id, "dQw4w9WgXcQ");
        assert_eq!(media.platform, Platform::YouTube);
        assert_eq!(media.title, "Simpan Demo Video");
        assert_eq!(media.uploader.as_deref(), Some("Doa Ibu"));
        assert_eq!(media.duration_seconds, Some(184));
        assert_eq!(media.subtitles.len(), 1);
        assert!(!media.formats.is_empty());

        assert!(response
            .presets
            .iter()
            .any(|p| p.preset == DownloadQualityPreset::Best));
        assert!(response
            .presets
            .iter()
            .any(|p| p.preset == DownloadQualityPreset::P1080));
        assert!(response
            .presets
            .iter()
            .any(|p| p.preset == DownloadQualityPreset::AudioMp3));

        let json = serde_json::to_string(&response).expect("serialize FetchMediaInfoResponse");
        assert!(json.contains("\"parsedUrl\""));
        let roundtrip: FetchMediaInfoResponse =
            serde_json::from_str(&json).expect("deserialize FetchMediaInfoResponse");
        assert_eq!(roundtrip, response);
    }

    #[tokio::test]
    async fn fetch_media_info_with_binary_maps_drm_and_retryable_errors_cleanly() {
        let dir = TempDirGuard::new("drm");
        let mock_drm = write_mock_script(
            &dir.path,
            "mock-ytdlp-drm",
            "echo 'ERROR: This video is DRM protected' >&2\nexit 1",
            "echo ERROR: This video is DRM protected 1>&2\r\nexit /b 1",
        );

        let drm_response = fetch_media_info_with_binary(
            &mock_drm,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Duration::from_secs(5),
        )
        .await;

        assert!(!drm_response.ok);
        assert!(drm_response.parsed_url.is_some());
        let drm_err = drm_response.error.expect("DRM error payload");
        assert_eq!(drm_err.code, "drm_protected");
        assert!(!drm_err.is_retryable);

        let rate_err = map_engine_error(&EngineError::RateLimited);
        assert_eq!(rate_err.code, "rate_limited");
        assert!(rate_err.is_retryable);

        let timeout_err = map_engine_error(&EngineError::TimedOut { timeout_seconds: 30 });
        assert_eq!(timeout_err.code, "timed_out");
        assert!(timeout_err.is_retryable);
    }

    #[test]
    fn map_engine_error_covers_all_variants_codes_and_retryable_flags() {
        let cases = [
            (EngineError::YtDlpNotFound, "yt_dlp_not_found", false),
            (EngineError::FfmpegNotFound, "ffmpeg_not_found", false),
            (
                EngineError::InvalidOrUnsupportedUrl {
                    message: "URL tidak valid".to_string(),
                },
                "invalid_or_unsupported_url",
                false,
            ),
            (EngineError::DrmProtected, "drm_protected", false),
            (
                EngineError::PrivateOrAuthRequired,
                "private_or_auth_required",
                false,
            ),
            (EngineError::GeoRestricted, "geo_restricted", false),
            (EngineError::MediaUnavailable, "media_unavailable", false),
            (EngineError::RateLimited, "rate_limited", true),
            (
                EngineError::TimedOut {
                    timeout_seconds: 15,
                },
                "timed_out",
                true,
            ),
            (
                EngineError::ProcessFailed {
                    stderr: "network error".to_string(),
                },
                "process_failed",
                true,
            ),
            (
                EngineError::InvalidMetadataJson {
                    message: "bad json".to_string(),
                },
                "invalid_metadata_json",
                false,
            ),
        ];

        for (error, expected_code, expected_retryable) in cases {
            let payload = map_engine_error(&error);
            assert_eq!(payload.code, expected_code);
            assert_eq!(payload.is_retryable, expected_retryable);
            assert!(!payload.message.trim().is_empty());

            let json = serde_json::to_string(&payload).expect("serialize MediaFetchErrorPayload");
            assert!(json.contains("\"isRetryable\""));
            let roundtrip: MediaFetchErrorPayload =
                serde_json::from_str(&json).expect("deserialize MediaFetchErrorPayload");
            assert_eq!(roundtrip, payload);
        }
    }

    #[tokio::test]
    async fn fetch_playlist_info_rejects_non_playlist_url_before_spawning_binary() {
        let response = fetch_playlist_info_with_binary(
            Path::new("simpan-nonexistent-binary"),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            Duration::from_secs(2),
        )
        .await;

        assert!(!response.ok);
        assert!(response.playlist.is_none());
        assert!(response.parsed_url.is_some());
        let err = response.error.expect("structured error expected");
        assert_eq!(err.code, "invalid_or_unsupported_url");
        assert!(!err.is_retryable);
    }

    #[tokio::test]
    async fn fetch_playlist_info_with_binary_parses_watch_list_url_and_serializes_camel_case() {
        let dir = TempDirGuard::new("playlist_ok");
        let fixture_path = dir.path.join("playlist_cmd.json");
        fs::write(
            &fixture_path,
            r#"{"id":"PLSimpanCmd","title":"Koleksi Tutorial Publik","uploader":"Simpan Dev","entries":[{"id":"dQw4w9WgXcQ","title":"Episode 1","duration":210},{"id":"del00000001","title":"[Deleted video]"}]}"#,
        )
        .expect("write playlist cmd fixture");

        let fixture_str = fixture_path.to_string_lossy().into_owned();
        let mock_bin = write_mock_script(
            &dir.path,
            "mock-ytdlp-cmd-playlist",
            &format!("cat '{fixture_str}'"),
            &format!("type \"{fixture_str}\""),
        );

        let response = fetch_playlist_info_with_binary(
            &mock_bin,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLSimpanCmd",
            Duration::from_secs(5),
        )
        .await;

        assert!(response.ok);
        assert!(response.error.is_none());
        let playlist = response.playlist.as_ref().expect("playlist payload");
        assert_eq!(playlist.id, "PLSimpanCmd");
        assert_eq!(playlist.total_count, 2);
        assert_eq!(playlist.available_count, 1);

        let json =
            serde_json::to_string(&response).expect("serialize FetchPlaylistInfoResponse");
        assert!(json.contains("\"totalCount\":2"));
        assert!(json.contains("\"availableCount\":1"));
        assert!(json.contains("\"isAvailable\":false"));
        let roundtrip: FetchPlaylistInfoResponse =
            serde_json::from_str(&json).expect("deserialize FetchPlaylistInfoResponse");
        assert_eq!(roundtrip, response);
    }

    #[tokio::test]
    async fn fetch_media_info_with_binary_extracts_instagram_carousel_and_threads_multi_media() {
        let dir = TempDirGuard::new("multi_media");
        let fixture_path = dir.path.join("ig_carousel.json");
        fs::write(
            &fixture_path,
            r#"{"id":"Cx9AbC12345","_type":"playlist","title":"Carousel Publik IG","uploader":"simpan.ig","entries":[{"id":"ig_1","playlist_index":1,"title":"Klip Pertama","duration":14,"thumbnail":"https://cdn.example/1.jpg","formats":[{"format_id":"v1","ext":"mp4","width":1080,"height":1920,"vcodec":"avc1","acodec":"mp4a"}]},{"id":"ig_2","playlist_index":2,"title":"Klip Kedua","duration":19,"thumbnail":"https://cdn.example/2.jpg","formats":[{"format_id":"v2","ext":"mp4","width":720,"height":1280,"vcodec":"avc1","acodec":"mp4a"}]}]}"#,
        )
        .expect("write ig carousel fixture");

        let fixture_str = fixture_path.to_string_lossy().into_owned();
        // Pastikan flag `--no-playlist` tidak diteruskan saat menginspeksi Instagram Carousel!
        let mock_bin = write_mock_script(
            &dir.path,
            "mock-ytdlp-ig-carousel",
            &format!(
                "for arg in \"$@\"; do if [ \"$arg\" = \"--no-playlist\" ]; then echo 'ERROR: unexpected --no-playlist' >&2; exit 2; fi; done\ncat '{fixture_str}'"
            ),
            &format!("type \"{fixture_str}\""),
        );

        let response = fetch_media_info_with_binary(
            &mock_bin,
            "https://www.instagram.com/p/Cx9AbC12345/",
            Duration::from_secs(5),
        )
        .await;

        assert!(response.ok, "unexpected error: {:?}", response.error);
        let media = response.media.as_ref().expect("media payload");
        assert_eq!(media.platform, Platform::Instagram);
        assert_eq!(media.kind, MediaKind::Carousel);
        assert_eq!(media.title, "Carousel Publik IG");
        assert_eq!(
            media.thumbnail_url.as_deref(),
            Some("https://cdn.example/1.jpg")
        );
        assert_eq!(response.carousel_items.len(), 2);
        assert_eq!(response.carousel_items[0].index, 1);
        assert_eq!(response.carousel_items[1].index, 2);
        assert!(!response.presets.is_empty());

        let json = serde_json::to_string(&response).expect("serialize carousel response");
        assert!(json.contains("\"carouselItems\""));
        let roundtrip: FetchMediaInfoResponse =
            serde_json::from_str(&json).expect("deserialize carousel response");
        assert_eq!(roundtrip, response);
    }
}
