use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::core::filesystem::{ensure_writable_directory, resolve_default_download_dir};

/// Respons terstruktur validasi folder tujuan unduhan untuk IPC `validate_download_dir`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadDirValidation {
    pub valid: bool,
    pub normalized_path: Option<String>,
    pub writable: bool,
    pub message: Option<String>,
}

/// Mengembalikan path folder unduhan default milik sistem pengguna (atau fallback aman).
#[tauri::command]
pub fn get_default_download_dir(app: AppHandle) -> String {
    let os_download_dir = app.path().download_dir().ok();
    resolve_default_download_dir(os_download_dir)
        .to_string_lossy()
        .into_owned()
}

/// Memvalidasi dan memastikan folder tujuan unduhan dapat ditulisi.
#[tauri::command]
pub fn validate_download_dir(path: String) -> DownloadDirValidation {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return DownloadDirValidation {
            valid: false,
            normalized_path: None,
            writable: false,
            message: Some("Folder tujuan unduhan belum dipilih.".to_string()),
        };
    }

    match ensure_writable_directory(Path::new(trimmed)) {
        Ok(verified) => DownloadDirValidation {
            valid: true,
            normalized_path: Some(verified.to_string_lossy().into_owned()),
            writable: true,
            message: None,
        },
        Err(message) => DownloadDirValidation {
            valid: false,
            normalized_path: None,
            writable: false,
            message: Some(message),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simpan_cmd_fs_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp cmd fs dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn validate_download_dir_validates_writable_folder_and_serializes_camel_case() {
        let dir = TempDirGuard::new("valid");
        let response = validate_download_dir(dir.path.to_string_lossy().into_owned());

        assert!(response.valid);
        assert!(response.writable);
        assert_eq!(
            response.normalized_path.as_deref(),
            Some(dir.path.to_string_lossy().as_ref())
        );
        assert_eq!(response.message, None);

        let json = serde_json::to_string(&response).expect("serialize DownloadDirValidation");
        assert!(json.contains("\"normalizedPath\""));
        let roundtrip: DownloadDirValidation =
            serde_json::from_str(&json).expect("deserialize DownloadDirValidation");
        assert_eq!(roundtrip, response);
    }

    #[test]
    fn validate_download_dir_rejects_empty_and_file_paths() {
        let empty = validate_download_dir("   ".to_string());
        assert!(!empty.valid);
        assert!(!empty.writable);
        assert!(empty.message.is_some());

        let dir = TempDirGuard::new("file_conflict");
        let file_path = dir.path.join("conflict.txt");
        fs::write(&file_path, b"data").expect("write conflict file");

        let file_resp = validate_download_dir(file_path.to_string_lossy().into_owned());
        assert!(!file_resp.valid);
        assert!(!file_resp.writable);
        assert!(file_resp.message.unwrap_or_default().contains("bukan sebuah folder"));
    }
}
