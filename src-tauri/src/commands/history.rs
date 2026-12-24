use serde::{Deserialize, Serialize};
use tauri::State;

use crate::core::storage::history::{HistoryFilter, HistoryQueryResult, HistoryStore};

/// Respons terstruktur untuk aksi mutasi riwayat unduhan
/// (`delete_history_entry` dan `clear_download_history`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryActionResponse {
    pub ok: bool,
    pub removed_count: usize,
    pub total_count: usize,
    pub history_path: String,
    pub error_message: Option<String>,
}

/// Mengambil daftar riwayat unduhan lokal dengan dukungan pencarian teks,
/// filter 7 platform, dan batas jumlah hasil (`limit`).
#[tauri::command]
pub fn get_download_history(
    store: State<'_, HistoryStore>,
    filter: Option<HistoryFilter>,
) -> HistoryQueryResult {
    store.query(filter)
}

/// Menghapus satu entri riwayat unduhan lokal berdasarkan `entry_id`.
#[tauri::command]
pub fn delete_history_entry(
    store: State<'_, HistoryStore>,
    entry_id: String,
) -> HistoryActionResponse {
    let history_path = store.path().to_string_lossy().into_owned();

    match store.delete(&entry_id) {
        Ok(true) => HistoryActionResponse {
            ok: true,
            removed_count: 1,
            total_count: store.len(),
            history_path,
            error_message: None,
        },
        Ok(false) => HistoryActionResponse {
            ok: false,
            removed_count: 0,
            total_count: store.len(),
            history_path,
            error_message: Some(format!(
                "Entri riwayat '{}' tidak ditemukan.",
                entry_id.trim()
            )),
        },
        Err(message) => HistoryActionResponse {
            ok: false,
            removed_count: 0,
            total_count: store.len(),
            history_path,
            error_message: Some(message),
        },
    }
}

/// Menghapus seluruh riwayat unduhan lokal dan menyimpannya ke `history.json`.
#[tauri::command]
pub fn clear_download_history(store: State<'_, HistoryStore>) -> HistoryActionResponse {
    let history_path = store.path().to_string_lossy().into_owned();

    match store.clear() {
        Ok(removed_count) => HistoryActionResponse {
            ok: true,
            removed_count,
            total_count: store.len(),
            history_path,
            error_message: None,
        },
        Err(message) => HistoryActionResponse {
            ok: false,
            removed_count: 0,
            total_count: store.len(),
            history_path,
            error_message: Some(message),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    use crate::core::models::{DownloadQualityPreset, Platform};
    use crate::core::storage::history::HistoryEntry;

    #[test]
    fn history_action_and_query_responses_serialize_as_camel_case_json() {
        let action = HistoryActionResponse {
            ok: true,
            removed_count: 1,
            total_count: 4,
            history_path: "C:/Users/demo/AppData/Roaming/Simpan/history.json".to_string(),
            error_message: None,
        };

        let action_json = serde_json::to_string(&action).expect("serialize HistoryActionResponse");
        assert!(action_json.contains("\"removedCount\":1"));
        assert!(action_json.contains("\"totalCount\":4"));
        assert!(action_json.contains("\"historyPath\":"));
        assert!(action_json.contains("\"errorMessage\":null"));

        let roundtrip: HistoryActionResponse =
            serde_json::from_str(&action_json).expect("deserialize HistoryActionResponse");
        assert_eq!(roundtrip, action);

        let mut platform_counts = HashMap::new();
        platform_counts.insert(Platform::YouTube, 1);
        platform_counts.insert(Platform::TikTok, 0);

        let query_res = HistoryQueryResult {
            entries: vec![HistoryEntry {
                id: "hist-1".to_string(),
                url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
                platform: Platform::YouTube,
                title: "Simpan History Sample".to_string(),
                uploader: Some("Simpan Dev".to_string()),
                thumbnail_url: None,
                preset: DownloadQualityPreset::Best,
                output_dir: "/home/demo/Downloads".to_string(),
                output_path: Some("/home/demo/Downloads/sample.mp4".to_string()),
                filesize_bytes: Some(1_048_576),
                downloaded_at_epoch_ms: 1_700_000_000_000,
            }],
            total_count: 1,
            filtered_count: 1,
            platform_counts,
        };

        let query_json = serde_json::to_string(&query_res).expect("serialize HistoryQueryResult");
        assert!(query_json.contains("\"totalCount\":1"));
        assert!(query_json.contains("\"filteredCount\":1"));
        assert!(query_json.contains("\"platformCounts\":"));
        assert!(query_json.contains("\"youtube\":1"));
        assert!(query_json.contains("\"downloadedAtEpochMs\":1700000000000"));
        assert!(query_json.contains("\"filesizeBytes\":1048576"));
    }
}
