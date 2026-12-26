//! Media inspection, format normalization, download execution, and `yt-dlp` update engine.

pub mod android_muxer;
pub mod audio;
pub mod auto_install;
pub mod carousel;
pub mod download;
pub mod fast_download;
pub mod formats;
pub mod metadata;
pub mod playlist;
pub mod progress;
pub mod runner;
pub mod social_fast;
pub mod updater;
pub mod youtube_fast;

use serde::{Deserialize, Serialize};

/// Structured error categories returned by `yt-dlp` and `FFmpeg` engine operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum EngineError {
    YtDlpNotFound,
    FfmpegNotFound,
    InvalidOrUnsupportedUrl { message: String },
    DrmProtected,
    PrivateOrAuthRequired,
    GeoRestricted,
    MediaUnavailable,
    RateLimited,
    TimedOut { timeout_seconds: u64 },
    ProcessFailed { stderr: String },
    InvalidMetadataJson { message: String },
}

impl EngineError {
    /// Pesan ramah berbahasa Indonesia untuk ditampilkan pada UI frontend.
    pub fn user_message(&self) -> String {
        match self {
            EngineError::YtDlpNotFound => {
                "Binary yt-dlp tidak ditemukan di sistem. Silakan pasang yt-dlp melalui panduan Dependency Doctor.".to_string()
            }
            EngineError::FfmpegNotFound => {
                "Binary FFmpeg tidak ditemukan di sistem. FFmpeg diperlukan untuk ekstraksi audio MP3/M4A, embed cover thumbnail, dan penggabungan video HD.".to_string()
            }
            EngineError::InvalidOrUnsupportedUrl { message } => message.clone(),
            EngineError::DrmProtected => {
                "Konten ini dilindungi DRM. Simpan hanya mendukung video dan audio publik (non-DRM).".to_string()
            }
            EngineError::PrivateOrAuthRequired => {
                "Konten ini bersifat privat atau dibatasi login oleh platform. Untuk postingan publik Instagram/Facebook yang meminta login, aktifkan opsi Browser Cookies di Settings (Advanced).".to_string()
            }
            EngineError::GeoRestricted => {
                "Konten ini dibatasi berdasarkan wilayah oleh platform sumber.".to_string()
            }
            EngineError::MediaUnavailable => {
                "Media tidak tersedia, tidak memiliki video (hanya foto/teks), atau tautan sudah dihapus.".to_string()
            }
            EngineError::RateLimited => {
                "Platform membatasi akses anonim sementara (HTTP 429 / rate-limit). Tunggu sebentar, ganti jaringan, atau aktifkan Browser Cookies di Settings (Advanced).".to_string()
            }
            EngineError::TimedOut { timeout_seconds } => {
                format!("Pengambilan informasi media melebihi batas waktu ({timeout_seconds} detik). Periksa koneksi lalu coba lagi.")
            }
            EngineError::ProcessFailed { stderr } => {
                if stderr.trim().is_empty() {
                    "Gagal mengambil informasi media dari yt-dlp.".to_string()
                } else {
                    format!("yt-dlp gagal memproses tautan: {}", stderr.trim())
                }
            }
            EngineError::InvalidMetadataJson { message } => {
                format!("Metadata dari yt-dlp tidak dapat dibaca: {message}")
            }
        }
    }
}
