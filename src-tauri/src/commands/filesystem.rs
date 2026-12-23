use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::core::filesystem::{
    ensure_writable_directory, resolve_default_download_dir, resolve_existing_file_path,
    resolve_reveal_target, RevealTarget,
};

/// Respons terstruktur untuk aksi membuka file hasil atau menyorotnya di folder sistem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenActionResponse {
    pub ok: bool,
    pub target_path: Option<String>,
    pub message: Option<String>,
}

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

/// Membuka file video/audio hasil unduhan dengan aplikasi pemutar bawaan OS via `tauri-plugin-opener`.
#[tauri::command]
pub fn open_downloaded_file(app: AppHandle, path: String) -> OpenActionResponse {
    let resolved = match resolve_existing_file_path(&path) {
        Ok(file) => file,
        Err(message) => {
            return OpenActionResponse {
                ok: false,
                target_path: None,
                message: Some(message),
            };
        }
    };

    let target_str = resolved.to_string_lossy().into_owned();
    match app.opener().open_path(&target_str, None::<&str>) {
        Ok(()) => OpenActionResponse {
            ok: true,
            target_path: Some(target_str),
            message: None,
        },
        Err(err) => OpenActionResponse {
            ok: false,
            target_path: Some(target_str),
            message: Some(format!(
                "Gagal membuka file dengan aplikasi bawaan sistem: {err}"
            )),
        },
    }
}

/// Menyorot file hasil unduhan di Explorer/Finder/file manager OS (atau membuka folder tujuannya)
/// melalui `tauri-plugin-opener`.
#[tauri::command]
pub fn reveal_in_folder(
    app: AppHandle,
    path: Option<String>,
    fallback_dir: Option<String>,
) -> OpenActionResponse {
    let target = match resolve_reveal_target(path.as_deref(), fallback_dir.as_deref()) {
        Ok(target) => target,
        Err(message) => {
            return OpenActionResponse {
                ok: false,
                target_path: None,
                message: Some(message),
            };
        }
    };

    match target {
        RevealTarget::File(file_path) => {
            let target_str = file_path.to_string_lossy().into_owned();
            match app.opener().reveal_item_in_dir(&file_path) {
                Ok(()) => OpenActionResponse {
                    ok: true,
                    target_path: Some(target_str),
                    message: None,
                },
                Err(err) => OpenActionResponse {
                    ok: false,
                    target_path: Some(target_str),
                    message: Some(format!(
                        "Gagal menampilkan file di folder sistem: {err}"
                    )),
                },
            }
        }
        RevealTarget::Directory(dir_path) => {
            let target_str = dir_path.to_string_lossy().into_owned();
            match app.opener().open_path(&target_str, None::<&str>) {
                Ok(()) => OpenActionResponse {
                    ok: true,
                    target_path: Some(target_str),
                    message: None,
                },
                Err(err) => OpenActionResponse {
                    ok: false,
                    target_path: Some(target_str),
                    message: Some(format!("Gagal membuka folder tujuan: {err}")),
                },
            }
        }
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

    #[test]
    fn open_action_response_serializes_as_camel_case_json() {
        let resp = OpenActionResponse {
            ok: true,
            target_path: Some("C:/Users/demo/Downloads/Simpan.mp4".to_string()),
            message: None,
        };

        let json = serde_json::to_string(&resp).expect("serialize OpenActionResponse");
        assert!(json.contains("\"targetPath\":\"C:/Users/demo/Downloads/Simpan.mp4\""));
        assert!(json.contains("\"ok\":true"));

        let roundtrip: OpenActionResponse =
            serde_json::from_str(&json).expect("deserialize OpenActionResponse");
        assert_eq!(roundtrip, resp);
    }

    #[test]
    fn open_action_response_serializes_error_payload_as_camel_case() {
        let err_resp = OpenActionResponse {
            ok: false,
            target_path: None,
            message: Some("File tidak ditemukan di disk.".to_string()),
        };

        let json = serde_json::to_string(&err_resp).expect("serialize error OpenActionResponse");
        assert!(json.contains("\"ok\":false"));
        assert!(json.contains("\"targetPath\":null"));
        assert!(json.contains("\"message\":\"File tidak ditemukan di disk.\""));

        let roundtrip: OpenActionResponse =
            serde_json::from_str(&json).expect("deserialize error OpenActionResponse");
        assert_eq!(roundtrip, err_resp);
    }
}
