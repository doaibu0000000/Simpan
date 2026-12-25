use serde::{Deserialize, Serialize};

/// 7 platform media sosial publik yang didukung oleh Simpan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    TikTok,
    YouTube,
    Instagram,
    Facebook,
    X,
    Pinterest,
    Threads,
}

impl Platform {
    pub const ALL: [Platform; 7] = [
        Platform::TikTok,
        Platform::YouTube,
        Platform::Instagram,
        Platform::Facebook,
        Platform::X,
        Platform::Pinterest,
        Platform::Threads,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            Platform::TikTok => "TikTok",
            Platform::YouTube => "YouTube",
            Platform::Instagram => "Instagram",
            Platform::Facebook => "Facebook",
            Platform::X => "X (Twitter)",
            Platform::Pinterest => "Pinterest",
            Platform::Threads => "Threads",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Audio,
    Playlist,
    Carousel,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatOption {
    pub format_id: String,
    pub label: String,
    pub extension: String,
    pub resolution: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub vcodec: Option<String>,
    #[serde(default)]
    pub acodec: Option<String>,
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    pub fps: Option<u32>,
    pub filesize_bytes: Option<u64>,
    pub has_video: bool,
    pub has_audio: bool,
    pub is_audio_only: bool,
    /// URL stream HTTPS langsung hasil ekstraksi `yt-dlp` untuk akselerasi unduhan paralel Rust.
    #[serde(default, skip_serializing)]
    pub stream_url: Option<String>,
    /// Header HTTP spesifik stream (mis. User-Agent/Referer) yang diperlukan saat mengunduh langsung.
    #[serde(default, skip_serializing)]
    pub http_headers: std::collections::HashMap<String, String>,
    /// True bila stream berupa berkas HTTPS langsung (bukan manifest HLS `.m3u8`).
    #[serde(default, skip_serializing)]
    pub is_direct_http: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrack {
    pub lang: String,
    pub label: String,
    pub is_auto_generated: bool,
}

/// Mode penanganan subtitle publik saat mengunduh video (mis. YouTube CC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleDownloadMode {
    /// Tidak mengunduh subtitle.
    #[default]
    None,
    /// Unduh file subtitle terpisah berformat `.srt` di samping video.
    SrtFile,
    /// Tanamkan (embed) subtitle langsung ke dalam kontainer video via FFmpeg.
    Embed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub id: String,
    pub url: String,
    pub platform: Platform,
    pub kind: MediaKind,
    pub title: String,
    pub uploader: Option<String>,
    pub duration_seconds: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub formats: Vec<FormatOption>,
    pub subtitles: Vec<SubtitleTrack>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "formatId", rename_all = "snake_case")]
pub enum DownloadQualityPreset {
    Best,
    P1080,
    P720,
    P480,
    AudioMp3,
    AudioM4a,
    SubtitleOnly,
    Custom(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Inspecting,
    Downloading,
    Muxing,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub task_id: String,
    pub percent: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bytes_per_sec: Option<u64>,
    pub eta_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub url: String,
    pub platform: Platform,
    pub output_dir: String,
    pub preset: DownloadQualityPreset,
    pub embed_subtitles: bool,
    pub subtitle_lang: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    pub id: String,
    pub request: DownloadRequest,
    pub title: Option<String>,
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub duration_seconds: Option<u64>,
    #[serde(default)]
    pub file_ext: Option<String>,
    #[serde(default)]
    pub format_display: Option<String>,
    pub status: DownloadStatus,
    pub progress: Option<DownloadProgress>,
    pub output_path: Option<String>,
    pub error_message: Option<String>,
    pub created_at_epoch_ms: u64,
    pub updated_at_epoch_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyStatus {
    pub name: String,
    pub installed: bool,
    pub version: Option<String>,
    pub path: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_all_has_seven_distinct_platforms() {
        assert_eq!(Platform::ALL.len(), 7);
        assert_eq!(Platform::X.display_name(), "X (Twitter)");
        assert_eq!(Platform::Threads.display_name(), "Threads");
    }

    #[test]
    fn platform_serializes_as_lowercase() {
        assert_eq!(
            serde_json::to_string(&Platform::TikTok).unwrap(),
            "\"tiktok\""
        );
        assert_eq!(
            serde_json::to_string(&Platform::YouTube).unwrap(),
            "\"youtube\""
        );
        assert_eq!(serde_json::to_string(&Platform::X).unwrap(), "\"x\"");
    }

    #[test]
    fn download_task_roundtrips_json() {
        let task = DownloadTask {
            id: "task-001".to_string(),
            request: DownloadRequest {
                url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
                platform: Platform::YouTube,
                output_dir: "C:/Users/demo/Downloads".to_string(),
                preset: DownloadQualityPreset::P1080,
                embed_subtitles: true,
                subtitle_lang: Some("id".to_string()),
            },
            title: Some("Sample Public Video".to_string()),
            thumbnail_url: None,
            duration_seconds: Some(60),
            file_ext: Some("mp4".to_string()),
            format_display: Some("1920x1080".to_string()),
            status: DownloadStatus::Queued,
            progress: None,
            output_path: None,
            error_message: None,
            created_at_epoch_ms: 1_700_000_000_000,
            updated_at_epoch_ms: 1_700_000_000_000,
        };

        let json = serde_json::to_string(&task).expect("serialize DownloadTask");
        let parsed: DownloadTask = serde_json::from_str(&json).expect("deserialize DownloadTask");
        assert_eq!(parsed, task);
    }

    #[test]
    fn custom_quality_preset_serializes_with_tag_and_format_id() {
        let preset = DownloadQualityPreset::Custom("137+140".to_string());
        let json = serde_json::to_string(&preset).unwrap();
        assert!(json.contains("\"type\":\"custom\""));
        assert!(json.contains("\"formatId\":\"137+140\""));
    }
}
