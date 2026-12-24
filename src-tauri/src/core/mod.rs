//! Core domain logic for Simpan (independent of Tauri window plumbing).
//!
//! - [`dependencies`]: `yt-dlp` and `ffmpeg` binary discovery and version checks.
//! - [`engine`]: `yt-dlp` / `FFmpeg` metadata inspection, argument building, runner, and updater.
//! - [`filesystem`]: output directory validation and collision-safe filename resolution.
//! - [`models`]: serializable domain types shared 1:1 with TypeScript (`src/types/media.ts`).
//! - [`platform`]: URL parsers and normalizers for all 7 supported public platforms.
//! - [`queue`]: concurrency-bounded async download queue (`tokio::sync::Semaphore`).
//! - [`storage`]: atomic local JSON stores for `settings.json` and `history.json`.

pub mod dependencies;
pub mod engine;
pub mod filesystem;
pub mod models;
pub mod platform;
pub mod queue;
pub mod storage;

use models::Platform;

/// Display names of all 7 public platforms supported by Simpan.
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
