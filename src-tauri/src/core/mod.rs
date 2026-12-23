/// Daftar 7 platform publik yang menjadi target Simpan.
/// Parser URL dan logika masing-masing platform akan dibangun bertahap mulai PR #01 & Fase 2.
pub const SUPPORTED_PLATFORMS: [&str; 7] = [
    "TikTok",
    "YouTube",
    "Instagram",
    "Facebook",
    "X (Twitter)",
    "Pinterest",
    "Threads",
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
