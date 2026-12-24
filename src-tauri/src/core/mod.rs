pub mod dependencies;
pub mod engine;
pub mod filesystem;
pub mod models;
pub mod platform;
pub mod queue;
pub mod storage;

use models::Platform;

/// Daftar nama tampilan 7 platform publik yang didukung Simpan.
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
