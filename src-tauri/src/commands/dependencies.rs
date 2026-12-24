use serde::{Deserialize, Serialize};

use crate::core::dependencies::check_all_dependencies;
use crate::core::engine::updater::{
    check_current_ytdlp_status, run_current_ytdlp_update, YtDlpUpdateActionResult,
    YtDlpUpdateStatus,
};
use crate::core::models::DependencyStatus;

/// Ringkasan status kesehatan dependensi eksternal (`yt-dlp` dan `ffmpeg`)
/// yang dikirim ke frontend melalui Tauri IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyHealthReport {
    pub all_ready: bool,
    pub missing: Vec<String>,
    pub dependencies: Vec<DependencyStatus>,
    pub platform_os: String,
}

/// Menyusun `DependencyHealthReport` secara deterministik dari daftar status dependensi.
pub fn build_health_report(dependencies: Vec<DependencyStatus>) -> DependencyHealthReport {
    let missing: Vec<String> = dependencies
        .iter()
        .filter(|dep| !dep.installed)
        .map(|dep| dep.name.clone())
        .collect();

    DependencyHealthReport {
        all_ready: !dependencies.is_empty() && missing.is_empty(),
        missing,
        dependencies,
        platform_os: std::env::consts::OS.to_string(),
    }
}

/// Tauri IPC command untuk memeriksa kesiapan `yt-dlp` dan `ffmpeg` di mesin pengguna.
#[tauri::command]
pub fn check_dependencies() -> DependencyHealthReport {
    build_health_report(check_all_dependencies())
}

/// Tauri IPC command untuk memeriksa status kesegaran versi `yt-dlp` dan perintah pembaruan rekomendasi.
#[tauri::command]
pub fn check_ytdlp_update_status() -> YtDlpUpdateStatus {
    check_current_ytdlp_status()
}

/// Tauri IPC command untuk menjalankan bantuan pembaruan `yt-dlp -U` secara async dengan timeout aman.
#[tauri::command]
pub async fn run_ytdlp_update() -> YtDlpUpdateActionResult {
    run_current_ytdlp_update().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::dependencies::{FFMPEG_BINARY, YT_DLP_BINARY};

    fn sample_dep(name: &str, installed: bool, version: Option<&str>) -> DependencyStatus {
        DependencyStatus {
            name: name.to_string(),
            installed,
            version: version.map(ToString::to_string),
            path: installed.then(|| format!("/usr/bin/{name}")),
        }
    }

    #[test]
    fn health_report_is_ready_when_all_dependencies_installed() {
        let report = build_health_report(vec![
            sample_dep(YT_DLP_BINARY, true, Some("2026.03.17")),
            sample_dep(FFMPEG_BINARY, true, Some("8.0.1")),
        ]);

        assert!(report.all_ready);
        assert!(report.missing.is_empty());
        assert_eq!(report.dependencies.len(), 2);
        assert_eq!(report.platform_os, std::env::consts::OS);
    }

    #[test]
    fn health_report_lists_missing_dependencies() {
        let report = build_health_report(vec![
            sample_dep(YT_DLP_BINARY, false, None),
            sample_dep(FFMPEG_BINARY, true, Some("9.0.2")),
        ]);

        assert!(!report.all_ready);
        assert_eq!(report.missing, vec![YT_DLP_BINARY.to_string()]);
    }

    #[test]
    fn health_report_is_not_ready_when_empty() {
        let report = build_health_report(vec![]);
        assert!(!report.all_ready);
        assert!(report.missing.is_empty());
    }

    #[test]
    fn check_dependencies_command_returns_valid_serializable_report() {
        let report = check_dependencies();
        assert_eq!(report.dependencies.len(), 2);
        assert_eq!(report.dependencies[0].name, YT_DLP_BINARY);
        assert_eq!(report.dependencies[1].name, FFMPEG_BINARY);

        let expected_missing_count = report
            .dependencies
            .iter()
            .filter(|dep| !dep.installed)
            .count();
        assert_eq!(report.missing.len(), expected_missing_count);
        assert_eq!(report.all_ready, expected_missing_count == 0);

        let json = serde_json::to_string(&report).expect("serialize DependencyHealthReport");
        assert!(json.contains("\"allReady\""));
        assert!(json.contains("\"platformOs\""));

        let parsed: DependencyHealthReport =
            serde_json::from_str(&json).expect("deserialize DependencyHealthReport");
        assert_eq!(parsed, report);
    }

    #[test]
    fn ytdlp_update_status_and_action_result_serialize_as_camel_case_json() {
        use crate::core::engine::updater::{
            YtDlpFreshness, YtDlpInstallMethod, YtDlpUpdateOutcome,
        };

        let status = YtDlpUpdateStatus {
            installed: true,
            current_version: Some("2026.07.01".to_string()),
            binary_path: Some("C:/Tools/yt-dlp.exe".to_string()),
            freshness: YtDlpFreshness::Outdated,
            age_days: Some(176),
            is_outdated: true,
            needs_attention: true,
            install_method: YtDlpInstallMethod::Standalone,
            can_self_update: true,
            recommended_command: "yt-dlp -U".to_string(),
            summary_message: "yt-dlp perlu diperbarui.".to_string(),
            platform_os: "windows".to_string(),
        };

        let status_json = serde_json::to_string(&status).expect("serialize YtDlpUpdateStatus");
        assert!(status_json.contains("\"currentVersion\":\"2026.07.01\""));
        assert!(status_json.contains("\"ageDays\":176"));
        assert!(status_json.contains("\"isOutdated\":true"));
        assert!(status_json.contains("\"canSelfUpdate\":true"));
        assert!(status_json.contains("\"recommendedCommand\":\"yt-dlp -U\""));

        let action = YtDlpUpdateActionResult {
            ok: true,
            outcome: YtDlpUpdateOutcome::Updated,
            previous_version: Some("2026.07.01".to_string()),
            new_version: Some("2026.12.24".to_string()),
            recommended_command: "yt-dlp -U".to_string(),
            message: "yt-dlp berhasil diperbarui.".to_string(),
            raw_output: Some("Updated yt-dlp to stable@2026.12.24".to_string()),
        };

        let action_json =
            serde_json::to_string(&action).expect("serialize YtDlpUpdateActionResult");
        assert!(action_json.contains("\"outcome\":\"updated\""));
        assert!(action_json.contains("\"previousVersion\":\"2026.07.01\""));
        assert!(action_json.contains("\"newVersion\":\"2026.12.24\""));
    }
}
