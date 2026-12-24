pub mod commands;
pub mod core;

use crate::core::queue::DownloadQueueManager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(DownloadQueueManager::new())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::dependencies::check_dependencies,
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
            commands::queue::clear_finished_tasks
        ])
        .run(tauri::generate_context!())
        .expect("error while running Simpan Tauri application");
}
