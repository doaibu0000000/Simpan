//! Logika domain inti Simpan — 100% murni Rust, terpisah dari antarmuka `egui`.
//!
//! - [`dependencies`]: Deteksi binary `yt-dlp` dan `ffmpeg` serta pembacaan versi.
//! - [`diagnostics`]: Generator laporan diagnostik ramah privasi (redaksi kredensial proxy).
//! - [`engine`]: Inspeksi metadata `yt-dlp`, perakitan argumen aman, runner async, dan updater.
//! - [`filesystem`]: Validasi folder tujuan, sanitasi & anti-kolisi nama berkas.
//! - [`formatters`]: Pemformatan ukuran berkas, durasi, kecepatan, ETA, dan waktu (Bahasa Indonesia).
//! - [`http`]: Klien HTTP murni Rust (`ureq`) untuk fallback Threads & pemuatan thumbnail.
//! - [`models`]: Model domain inti untuk 7 platform media sosial publik.
//! - [`platform`]: Parser, validator, dan normalizer URL 7 platform publik.
//! - [`queue`]: Antrean unduhan paralel async berbasis `tokio::sync::Semaphore` (1–6).
//! - [`service`]: Layanan aplikasi tingkat tinggi untuk inspeksi, antrean, dan aksi sistem.
//! - [`storage`]: Penyimpanan atomik JSON lokal untuk `settings.json` dan `history.json`.

pub mod android_bridge;
pub mod dependencies;
pub mod diagnostics;
pub mod engine;
pub mod filesystem;
pub mod formatters;
pub mod http;
pub mod models;
pub mod platform;
pub mod queue;
pub mod service;
pub mod storage;

use models::Platform;

/// Nama tampilan dari seluruh 7 platform media sosial publik yang didukung Simpan.
pub const SUPPORTED_PLATFORMS: [&str; 7] = [
    Platform::TikTok.display_name(),
    Platform::YouTube.display_name(),
    Platform::Instagram.display_name(),
    Platform::Facebook.display_name(),
    Platform::X.display_name(),
    Platform::Pinterest.display_name(),
    Platform::Threads.display_name(),
];

#[cfg(test)]
mod tests {
    use super::SUPPORTED_PLATFORMS;

    #[test]
    fn lists_all_seven_target_platforms() {
        assert_eq!(SUPPORTED_PLATFORMS.len(), 7);
        assert!(SUPPORTED_PLATFORMS.contains(&"TikTok"));
        assert!(SUPPORTED_PLATFORMS.contains(&"YouTube"));
        assert!(SUPPORTED_PLATFORMS.contains(&"Instagram"));
        assert!(SUPPORTED_PLATFORMS.contains(&"Facebook"));
        assert!(SUPPORTED_PLATFORMS.contains(&"X (Twitter)"));
        assert!(SUPPORTED_PLATFORMS.contains(&"Pinterest"));
        assert!(SUPPORTED_PLATFORMS.contains(&"Threads"));
    }
}
