use serde::{Deserialize, Serialize};

use crate::core::dependencies::check_all_dependencies;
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
}
