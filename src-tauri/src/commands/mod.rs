pub mod dependencies;
pub mod download;
pub mod filesystem;
pub mod media;
pub mod platform;
pub mod queue;

pub use dependencies::{check_dependencies, DependencyHealthReport};
pub use download::{start_download, StartDownloadPayload, StartDownloadResponse};
pub use filesystem::{get_default_download_dir, validate_download_dir, DownloadDirValidation};
pub use media::{fetch_media_info, FetchMediaInfoResponse, MediaFetchErrorPayload};
pub use platform::{detect_platform, PlatformDetectionResponse};
pub use queue::{
    enqueue_download, get_download_queue, get_download_task, set_queue_concurrency,
    EnqueueDownloadResponse,
};

use serde::Serialize;

use crate::core::SUPPORTED_PLATFORMS;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct PingResponse {
    pub app: &'static str,
    pub version: &'static str,
    pub message: &'static str,
    pub supported_platforms: Vec<&'static str>,
}

#[tauri::command]
pub fn ping() -> PingResponse {
    PingResponse {
        app: "Simpan",
        version: env!("CARGO_PKG_VERSION"),
        message: "Backend Rust aktif dan siap menerima perintah",
        supported_platforms: SUPPORTED_PLATFORMS.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::ping;

    #[test]
    fn ping_returns_expected_metadata() {
        let res = ping();
        assert_eq!(res.app, "Simpan");
        assert_eq!(res.supported_platforms.len(), 7);
    }
}
