pub mod commands;
pub mod core;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::dependencies::check_dependencies,
            commands::platform::detect_platform,
            commands::media::fetch_media_info,
            commands::download::start_download,
            commands::filesystem::get_default_download_dir,
            commands::filesystem::validate_download_dir
        ])
        .run(tauri::generate_context!())
        .expect("error while running Simpan Tauri application");
}
