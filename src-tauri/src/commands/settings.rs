use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::queue::{DownloadQueueManager, EVENT_QUEUE_UPDATED};
use crate::core::storage::settings::{AppSettings, SettingsStore};

/// Respons terstruktur untuk seluruh command IPC pengaturan lokal (`get_app_settings`,
/// `update_app_settings`, dan `reset_app_settings`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsResponse {
    pub ok: bool,
    pub settings: AppSettings,
    pub config_path: String,
    pub error_message: Option<String>,
}

/// Mengambil pengaturan aplikasi aktif beserta lokasi file `settings.json` lokal.
#[tauri::command]
pub fn get_app_settings(store: State<'_, SettingsStore>) -> SettingsResponse {
    SettingsResponse {
        ok: true,
        settings: store.get(),
        config_path: store.path().to_string_lossy().into_owned(),
        error_message: None,
    }
}

/// Memvalidasi, menyimpan pengaturan ke `settings.json`, dan langsung menyinkronkan
/// batas paralelisme `DownloadQueueManager` yang sedang berjalan.
#[tauri::command]
pub fn update_app_settings(app: AppHandle, settings: AppSettings) -> SettingsResponse {
    let store = app.state::<SettingsStore>();
    let config_path = store.path().to_string_lossy().into_owned();

    match store.update(settings) {
        Ok(saved) => {
            let queue = app.state::<DownloadQueueManager>();
            let _ = queue.set_max_concurrency(saved.max_concurrent_downloads);
            let _ = app.emit(EVENT_QUEUE_UPDATED, queue.snapshot());

            SettingsResponse {
                ok: true,
                settings: saved,
                config_path,
                error_message: None,
            }
        }
        Err(message) => SettingsResponse {
            ok: false,
            settings: store.get(),
            config_path,
            error_message: Some(message),
        },
    }
}

/// Mengembalikan seluruh pengaturan ke nilai default, menyimpannya ke disk, dan
/// menyinkronkan batas paralelisme `DownloadQueueManager`.
#[tauri::command]
pub fn reset_app_settings(app: AppHandle) -> SettingsResponse {
    let store = app.state::<SettingsStore>();
    let config_path = store.path().to_string_lossy().into_owned();

    match store.reset() {
        Ok(defaults) => {
            let queue = app.state::<DownloadQueueManager>();
            let _ = queue.set_max_concurrency(defaults.max_concurrent_downloads);
            let _ = app.emit(EVENT_QUEUE_UPDATED, queue.snapshot());

            SettingsResponse {
                ok: true,
                settings: defaults,
                config_path,
                error_message: None,
            }
        }
        Err(message) => SettingsResponse {
            ok: false,
            settings: store.get(),
            config_path,
            error_message: Some(message),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_response_serializes_as_camel_case_json() {
        let resp = SettingsResponse {
            ok: true,
            settings: AppSettings::default(),
            config_path: "C:/Users/demo/AppData/Roaming/Simpan/settings.json".to_string(),
            error_message: None,
        };

        let json = serde_json::to_string(&resp).expect("serialize SettingsResponse");
        assert!(json.contains("\"configPath\":"));
        assert!(json.contains("\"errorMessage\":null"));
        assert!(json.contains("\"maxConcurrentDownloads\":2"));

        let roundtrip: SettingsResponse =
            serde_json::from_str(&json).expect("deserialize SettingsResponse");
        assert_eq!(roundtrip, resp);
    }
}
