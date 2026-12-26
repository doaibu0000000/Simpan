//! Generator ringkasan diagnostik ramah privasi dalam format Markdown berbahasa Indonesia.
//!
//! Secara otomatis menyamarkan kredensial (`user:pass@`) dari URL proxy serta tidak pernah
//! menyertakan path folder pribadi atau riwayat unduhan pengguna.

use std::time::{SystemTime, UNIX_EPOCH};

use url::Url;

use crate::core::dependencies::{FFMPEG_BINARY, YT_DLP_BINARY};
use crate::core::engine::updater::YtDlpUpdateStatus;
use crate::core::formatters::{
    format_audio_quality_label, format_preset_label, format_subtitle_mode_label,
    format_utc_timestamp,
};
use crate::core::service::DependencyHealthReport;
use crate::core::storage::settings::AppSettings;

/// Versi aplikasi Simpan dari metadata paket Cargo.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Menyamarkan kredensial (`username:password@`) dari URL proxy sebelum dicetak di diagnostik.
pub fn redact_proxy_url(raw_proxy: Option<&str>) -> String {
    let Some(trimmed) = raw_proxy.map(str::trim).filter(|s| !s.is_empty()) else {
        return "Langsung (tanpa proxy)".to_string();
    };

    match Url::parse(trimmed) {
        Ok(parsed) => {
            let has_creds = !parsed.username().is_empty() || parsed.password().is_some();
            let scheme = parsed.scheme();
            let Some(host) = parsed.host_str().filter(|h| !h.is_empty()) else {
                return format!("{scheme}://[host-tidak-valid]");
            };
            let host_port = match parsed.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_string(),
            };
            if has_creds {
                format!("{scheme}://***@{host_port}")
            } else {
                format!("{scheme}://{host_port}")
            }
        }
        Err(_) => "[URL proxy kustom]".to_string(),
    }
}

/// Menyusun laporan diagnostik Markdown ramah privasi yang siap disalin untuk laporan kendala.
pub fn build_diagnostics_report(
    settings: &AppSettings,
    dependencies: Option<&DependencyHealthReport>,
    yt_dlp_status: Option<&YtDlpUpdateStatus>,
    active_theme: &str,
) -> String {
    let os_label = dependencies
        .map(|d| d.platform_os.as_str())
        .or_else(|| yt_dlp_status.map(|s| s.platform_os.as_str()))
        .unwrap_or(std::env::consts::OS);

    let yt_dep = dependencies.and_then(|d| {
        d.dependencies
            .iter()
            .find(|item| item.name == YT_DLP_BINARY)
    });
    let ffmpeg_dep = dependencies.and_then(|d| {
        d.dependencies
            .iter()
            .find(|item| item.name == FFMPEG_BINARY)
    });

    let yt_line = if let Some(status) = yt_dlp_status {
        if status.installed {
            let ver = status
                .current_version
                .as_deref()
                .or_else(|| yt_dep.and_then(|d| d.version.as_deref()))
                .unwrap_or("?");
            let age = status
                .age_days
                .map(|d| format!(", ~{d} hari"))
                .unwrap_or_default();
            let freshness_str = match status.freshness {
                crate::core::engine::updater::YtDlpFreshness::NotInstalled => "NotInstalled",
                crate::core::engine::updater::YtDlpFreshness::Current => "Current",
                crate::core::engine::updater::YtDlpFreshness::Aging => "Aging",
                crate::core::engine::updater::YtDlpFreshness::Outdated => "Outdated",
                crate::core::engine::updater::YtDlpFreshness::Unknown => "Unknown",
            };
            let method_str = match status.install_method {
                crate::core::engine::updater::YtDlpInstallMethod::Standalone => "Standalone",
                crate::core::engine::updater::YtDlpInstallMethod::Winget => "Winget",
                crate::core::engine::updater::YtDlpInstallMethod::Scoop => "Scoop",
                crate::core::engine::updater::YtDlpInstallMethod::Homebrew => "Homebrew",
                crate::core::engine::updater::YtDlpInstallMethod::Pipx => "Pipx",
                crate::core::engine::updater::YtDlpInstallMethod::Pip => "Pip",
                crate::core::engine::updater::YtDlpInstallMethod::SystemPackage => "SystemPackage",
                crate::core::engine::updater::YtDlpInstallMethod::Unknown => "Unknown",
            };
            format!("Terpasang (v{ver}, status: {freshness_str}{age}, metode: {method_str})")
        } else {
            "Belum terpasang".to_string()
        }
    } else if let Some(dep) = yt_dep {
        if dep.installed {
            format!("Terpasang (v{})", dep.version.as_deref().unwrap_or("?"))
        } else {
            "Belum terpasang".to_string()
        }
    } else {
        "Belum diperiksa".to_string()
    };

    let ffmpeg_line = if let Some(dep) = ffmpeg_dep {
        if dep.installed {
            format!("Terpasang (v{})", dep.version.as_deref().unwrap_or("?"))
        } else {
            "Belum terpasang".to_string()
        }
    } else {
        "Belum diperiksa".to_string()
    };

    let rate_limit = settings
        .download_rate_limit
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Tanpa batas");
    let proxy_summary = redact_proxy_url(settings.proxy_url.as_deref());
    let cookies_summary = if settings
        .cookies_file
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        "cookies.txt (kustom)".to_string()
    } else if let Some(browser) = settings
        .cookies_from_browser
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        format!("Browser ({browser})")
    } else {
        "Tidak aktif (publik)".to_string()
    };
    let folder_mode = if settings
        .default_download_dir
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        "Folder kustom"
    } else {
        "Bawaan OS"
    };
    let theme_pref = settings.theme.as_deref().unwrap_or("gelap");
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let timestamp = format_utc_timestamp(now_secs);

    [
        format!("### Diagnostik Simpan v{APP_VERSION}"),
        format!("- **Waktu:** {timestamp}"),
        "- **Runtime:** Full Rust + egui (eframe OpenGL/glow)".to_string(),
        format!(
            "- **Sistem Operasi:** {os_label} ({})",
            std::env::consts::ARCH
        ),
        format!("- **yt-dlp:** {yt_line}"),
        format!("- **FFmpeg:** {ffmpeg_line}"),
        format!(
            "- **Preset Kualitas Bawaan:** {} (Audio: {})",
            format_preset_label(&settings.default_quality_preset),
            format_audio_quality_label(settings.default_audio_quality)
        ),
        format!(
            "- **Batas Paralel Antrean:** {}",
            settings.max_concurrent_downloads
        ),
        format!("- **Batas Kecepatan:** {rate_limit}"),
        format!("- **Proxy:** {proxy_summary}"),
        format!("- **Cookies Sesi:** {cookies_summary}"),
        format!("- **Folder Tujuan:** {folder_mode}"),
        format!(
            "- **Subtitle Bawaan:** {} ({})",
            format_subtitle_mode_label(settings.default_subtitle_mode),
            settings.default_subtitle_lang
        ),
        format!(
            "- **Pemantau Clipboard (Opt-In):** {}",
            if settings.clipboard_watcher_enabled {
                "Aktif"
            } else {
                "Mati"
            }
        ),
        format!("- **Tema:** {active_theme} (preferensi: {theme_pref})"),
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_proxy_url_masks_credentials_and_preserves_host_port() {
        assert_eq!(redact_proxy_url(None), "Langsung (tanpa proxy)");
        assert_eq!(
            redact_proxy_url(Some("http://127.0.0.1:8080")),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            redact_proxy_url(Some("socks5://rahasia:sandi123@proxy.contoh.id:1080")),
            "socks5://***@proxy.contoh.id:1080"
        );
    }

    #[test]
    fn build_diagnostics_report_hides_secrets_and_personal_paths() {
        let settings = AppSettings {
            default_download_dir: Some("C:/Users/AgungRahasia/Videos".to_string()),
            proxy_url: Some("http://user:supersecret@127.0.0.1:8888".to_string()),
            cookies_file: Some("C:/Users/AgungRahasia/cookies.txt".to_string()),
            ..AppSettings::default()
        };

        let report = build_diagnostics_report(&settings, None, None, "gelap");
        assert!(report.contains("Full Rust + egui"));
        assert!(report.contains("http://***@127.0.0.1:8888"));
        assert!(!report.contains("supersecret"));
        assert!(!report.contains("AgungRahasia"));
        assert!(report.contains("Folder kustom"));
        assert!(report.contains("cookies.txt (kustom)"));
    }
}
