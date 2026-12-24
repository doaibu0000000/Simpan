//! Tauri IPC command handlers invoked from the React frontend.
//!
//! Each submodule mirrors a domain boundary (dependencies, platform routing,
//! media inspection, downloads, queue management, filesystem actions, settings,
//! and download history).

pub mod dependencies;
pub mod download;
pub mod filesystem;
pub mod history;
pub mod media;
pub mod platform;
pub mod queue;
pub mod settings;

pub use dependencies::{
    check_dependencies, check_ytdlp_update_status, run_ytdlp_update, DependencyHealthReport,
};
pub use download::{start_download, StartDownloadPayload, StartDownloadResponse};
pub use filesystem::{
    get_default_download_dir, open_downloaded_file, reveal_in_folder, validate_download_dir,
    DownloadDirValidation, OpenActionResponse,
};
pub use history::{
    clear_download_history, delete_history_entry, get_download_history, HistoryActionResponse,
};
pub use media::{
    fetch_media_info, fetch_playlist_info, FetchMediaInfoResponse, FetchPlaylistInfoResponse,
    MediaFetchErrorPayload,
};
pub use platform::{detect_batch_platforms, detect_platform, PlatformDetectionResponse};
pub use queue::{
    cancel_download_task, clear_finished_tasks, enqueue_batch_downloads, enqueue_download,
    get_download_queue, get_download_task, remove_download_task, retry_download_task,
    set_queue_concurrency, BatchEnqueueFailure, ClearFinishedTasksResponse, EnqueueBatchPayload,
    EnqueueBatchResponse, EnqueueDownloadResponse, QueueActionResponse,
};
pub use settings::{
    get_app_settings, reset_app_settings, update_app_settings, SettingsResponse,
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
