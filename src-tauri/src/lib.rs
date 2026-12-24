//! Tauri v2 backend entry point for Simpan.
//!
//! Wires up local JSON persistence (`SettingsStore`, `HistoryStore`), the
//! Tokio-based `DownloadQueueManager`, Tauri dialog/opener plugins, and all
//! IPC commands exposed to the React frontend.

pub mod commands;
pub mod core;

use tauri::Manager;

use crate::core::queue::DownloadQueueManager;
use crate::core::storage::{HistoryStore, SettingsStore};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let config_dir = app.path().app_config_dir().ok();
            let settings_store = SettingsStore::load_from_config_dir(config_dir.clone());
            let history_store = HistoryStore::load_from_config_dir(config_dir);
            let initial_concurrency = settings_store.get().max_concurrent_downloads;
            app.manage(settings_store);
            app.manage(history_store);
            app.manage(DownloadQueueManager::with_concurrency(initial_concurrency));
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::dependencies::check_dependencies,
            commands::dependencies::check_ytdlp_update_status,
            commands::dependencies::run_ytdlp_update,
            commands::platform::detect_platform,
            commands::platform::detect_batch_platforms,
            commands::media::fetch_media_info,
            commands::media::fetch_playlist_info,
            commands::download::start_download,
            commands::filesystem::get_default_download_dir,
            commands::filesystem::validate_download_dir,
            commands::filesystem::open_downloaded_file,
            commands::filesystem::reveal_in_folder,
            commands::queue::enqueue_download,
            commands::queue::enqueue_batch_downloads,
            commands::queue::get_download_queue,
            commands::queue::get_download_task,
            commands::queue::set_queue_concurrency,
            commands::queue::cancel_download_task,
            commands::queue::retry_download_task,
            commands::queue::remove_download_task,
            commands::queue::clear_finished_tasks,
            commands::settings::get_app_settings,
            commands::settings::update_app_settings,
            commands::settings::reset_app_settings,
            commands::history::get_download_history,
            commands::history::delete_history_entry,
            commands::history::clear_download_history
        ])
        .run(tauri::generate_context!())
        .expect("error while running Simpan Tauri application");
}
