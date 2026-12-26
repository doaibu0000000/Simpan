use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::time::timeout;

use crate::core::dependencies::{
    detect_yt_dlp, find_binary_in_path, parse_yt_dlp_version, YT_DLP_BINARY,
};
use crate::core::models::DependencyStatus;

/// Batas hari rilis `yt-dlp` mulai disarankan diperbarui (peringatan ringan).
pub const YTDLP_AGING_THRESHOLD_DAYS: i64 = 45;

/// Batas hari rilis `yt-dlp` dianggap usang dan sangat disarankan diperbarui
/// agar extractor 7 platform publik tetap berjalan lancar.
pub const YTDLP_OUTDATED_THRESHOLD_DAYS: i64 = 90;

/// Timeout eksekusi `yt-dlp -U` agar UI tidak menggantung saat jaringan lambat.
pub const YTDLP_UPDATE_TIMEOUT_SECS: u64 = 45;

const MAX_RAW_OUTPUT_CHARS: usize = 600;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Representasi versi CalVer `yt-dlp` (`YYYY.MM.DD` atau `YYYY.MM.DD.patch`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct YtDlpCalVer {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub patch: Option<u64>,
}

/// Status kesegaran rilis `yt-dlp` berdasarkan tanggal CalVer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YtDlpFreshness {
    NotInstalled,
    Current,
    Aging,
    Outdated,
    Unknown,
}

/// Perkiraan metode instalasi `yt-dlp` dari lokasi binary untuk memilih perintah pembaruan terbaik.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YtDlpInstallMethod {
    Standalone,
    Winget,
    Scoop,
    Homebrew,
    Pipx,
    Pip,
    SystemPackage,
    Unknown,
}

/// Laporan status versi & rekomendasi pembaruan `yt-dlp` untuk frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtDlpUpdateStatus {
    pub installed: bool,
    pub current_version: Option<String>,
    pub binary_path: Option<String>,
    pub freshness: YtDlpFreshness,
    pub age_days: Option<i64>,
    pub is_outdated: bool,
    pub needs_attention: bool,
    pub install_method: YtDlpInstallMethod,
    pub can_self_update: bool,
    pub recommended_command: String,
    pub summary_message: String,
    pub platform_os: String,
}

/// Kategori hasil eksekusi helper pembaruan `yt-dlp -U`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YtDlpUpdateOutcome {
    UpToDate,
    Updated,
    ManagedExternally,
    NotInstalled,
    TimedOut,
    Failed,
}

/// Respons terstruktur dari eksekusi pembaruan `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtDlpUpdateActionResult {
    pub ok: bool,
    pub outcome: YtDlpUpdateOutcome,
    pub previous_version: Option<String>,
    pub new_version: Option<String>,
    pub recommended_command: String,
    pub message: String,
    pub raw_output: Option<String>,
}

/// Mem-parsing string versi CalVer `yt-dlp` (contoh: `2026.03.17`, `2026.03.17.1`, `2025.12.08.232812`).
pub fn parse_ytdlp_calver(raw: &str) -> Option<YtDlpCalVer> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return None;
    }

    let token = trimmed.split_whitespace().next()?;
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() < 3 || parts.len() > 4 {
        return None;
    }

    let year: i32 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    let day: u32 = parts[2].parse().ok()?;
    let patch = if parts.len() == 4 {
        Some(parts[3].parse::<u64>().ok()?)
    } else {
        None
    };

    if !(2020..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let max_day = days_in_month(year, month);
    if day > max_day {
        return None;
    }

    Some(YtDlpCalVer {
        year,
        month,
        day,
        patch,
    })
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Mengonversi tanggal kalender Gregorian (`year`, `month`, `day`) ke jumlah hari sejak
/// Unix epoch `1970-01-01` (algoritma Howard Hinnant, bebas dependensi eksternal).
pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe - 719_468
}

fn today_epoch_days() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0)
}

/// Memperkirakan metode instalasi `yt-dlp` dan perintah pembaruan yang paling sesuai.
pub fn detect_install_method(path: Option<&str>, platform_os: &str) -> YtDlpInstallMethod {
    let Some(raw_path) = path.map(str::trim).filter(|s| !s.is_empty()) else {
        return YtDlpInstallMethod::Unknown;
    };

    let normalized = raw_path.replace('\\', "/").to_ascii_lowercase();

    if normalized.contains("/winget/") {
        return YtDlpInstallMethod::Winget;
    }
    if normalized.contains("/scoop/") {
        return YtDlpInstallMethod::Scoop;
    }
    if normalized.contains("/homebrew/")
        || normalized.contains("/cellar/yt-dlp")
        || normalized.contains("/linuxbrew/")
    {
        return YtDlpInstallMethod::Homebrew;
    }
    if normalized.contains("/pipx/") {
        return YtDlpInstallMethod::Pipx;
    }
    if normalized.contains("/site-packages/")
        || normalized.contains("/python")
        || normalized.contains("/venv/")
        || normalized.contains("/.venv/")
        || normalized.contains("/conda/")
        || normalized.contains("/miniconda")
        || normalized.contains("/anaconda")
    {
        return YtDlpInstallMethod::Pip;
    }
    if platform_os == "linux"
        && (normalized.starts_with("/usr/bin/") || normalized.starts_with("/bin/"))
    {
        return YtDlpInstallMethod::SystemPackage;
    }

    YtDlpInstallMethod::Standalone
}

/// Mengembalikan perintah pembaruan rekomendasi sesuai metode instalasi & OS.
pub fn recommended_update_command(method: YtDlpInstallMethod, platform_os: &str) -> String {
    match method {
        YtDlpInstallMethod::Winget => "winget upgrade yt-dlp.yt-dlp".to_string(),
        YtDlpInstallMethod::Scoop => "scoop update yt-dlp".to_string(),
        YtDlpInstallMethod::Homebrew => "brew upgrade yt-dlp".to_string(),
        YtDlpInstallMethod::Pipx => "pipx upgrade yt-dlp".to_string(),
        YtDlpInstallMethod::Pip => "python -m pip install -U yt-dlp".to_string(),
        YtDlpInstallMethod::SystemPackage => {
            "pipx upgrade yt-dlp || sudo apt update && sudo apt install --only-upgrade yt-dlp"
                .to_string()
        }
        YtDlpInstallMethod::Standalone => "yt-dlp -U".to_string(),
        YtDlpInstallMethod::Unknown => match platform_os {
            "windows" => "winget upgrade yt-dlp.yt-dlp".to_string(),
            "macos" => "brew upgrade yt-dlp".to_string(),
            _ => "yt-dlp -U".to_string(),
        },
    }
}

/// Mengevaluasi status kesegaran versi `yt-dlp` secara deterministik terhadap `reference_epoch_days`.
pub fn evaluate_ytdlp_status(
    dep: &DependencyStatus,
    reference_epoch_days: i64,
    platform_os: &str,
) -> YtDlpUpdateStatus {
    let install_method = if dep.installed {
        detect_install_method(dep.path.as_deref(), platform_os)
    } else {
        YtDlpInstallMethod::Unknown
    };
    let recommended_command = if dep.installed {
        recommended_update_command(install_method, platform_os)
    } else {
        match platform_os {
            "windows" => "winget install yt-dlp.yt-dlp".to_string(),
            "macos" => "brew install yt-dlp".to_string(),
            _ => "pipx install yt-dlp".to_string(),
        }
    };
    let can_self_update = dep.installed
        && matches!(
            install_method,
            YtDlpInstallMethod::Standalone | YtDlpInstallMethod::Unknown
        );

    if !dep.installed {
        return YtDlpUpdateStatus {
            installed: false,
            current_version: None,
            binary_path: dep.path.clone(),
            freshness: YtDlpFreshness::NotInstalled,
            age_days: None,
            is_outdated: false,
            needs_attention: true,
            install_method,
            can_self_update: false,
            recommended_command,
            summary_message:
                "yt-dlp belum terpasang. Pasang yt-dlp agar 7 platform publik dapat diinspeksi dan diunduh."
                    .to_string(),
            platform_os: platform_os.to_string(),
        };
    }

    let Some(version_str) = dep
        .version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return YtDlpUpdateStatus {
            installed: true,
            current_version: None,
            binary_path: dep.path.clone(),
            freshness: YtDlpFreshness::Unknown,
            age_days: None,
            is_outdated: false,
            needs_attention: false,
            install_method,
            can_self_update,
            recommended_command,
            summary_message:
                "yt-dlp terpasang, tetapi nomor versinya tidak terbaca. Anda tetap dapat mengecek pembaruan."
                    .to_string(),
            platform_os: platform_os.to_string(),
        };
    };

    let Some(parsed) = parse_ytdlp_calver(version_str) else {
        return YtDlpUpdateStatus {
            installed: true,
            current_version: Some(version_str.to_string()),
            binary_path: dep.path.clone(),
            freshness: YtDlpFreshness::Unknown,
            age_days: None,
            is_outdated: false,
            needs_attention: false,
            install_method,
            can_self_update,
            recommended_command,
            summary_message: format!(
                "yt-dlp versi {version_str} terpasang (build non-CalVer). Pastikan tetap mutakhir bila terjadi gagal ekstrak."
            ),
            platform_os: platform_os.to_string(),
        };
    };

    let version_days = days_from_civil(parsed.year, parsed.month, parsed.day);
    let age_days = (reference_epoch_days - version_days).max(0);

    let (freshness, summary_message) = if age_days > YTDLP_OUTDATED_THRESHOLD_DAYS {
        (
            YtDlpFreshness::Outdated,
            format!(
                "yt-dlp v{version_str} berusia ~{age_days} hari (usang). Sangat disarankan memperbarui agar dukungan 7 platform tetap lancar."
            ),
        )
    } else if age_days > YTDLP_AGING_THRESHOLD_DAYS {
        (
            YtDlpFreshness::Aging,
            format!(
                "yt-dlp v{version_str} berusia ~{age_days} hari. Pertimbangkan memperbarui bila menemui kendala di YouTube, TikTok, atau Instagram."
            ),
        )
    } else {
        (
            YtDlpFreshness::Current,
            format!("yt-dlp v{version_str} tergolong baru (~{age_days} hari) dan siap digunakan."),
        )
    };

    let is_outdated = freshness == YtDlpFreshness::Outdated;
    let needs_attention = matches!(freshness, YtDlpFreshness::Aging | YtDlpFreshness::Outdated);

    YtDlpUpdateStatus {
        installed: true,
        current_version: Some(version_str.to_string()),
        binary_path: dep.path.clone(),
        freshness,
        age_days: Some(age_days),
        is_outdated,
        needs_attention,
        install_method,
        can_self_update,
        recommended_command,
        summary_message,
        platform_os: platform_os.to_string(),
    }
}

/// Memeriksa status kesegaran `yt-dlp` lokal saat ini di mesin pengguna.
pub fn check_current_ytdlp_status() -> YtDlpUpdateStatus {
    let dep = detect_yt_dlp();
    evaluate_ytdlp_status(&dep, today_epoch_days(), std::env::consts::OS)
}

fn truncate_output(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().count() <= MAX_RAW_OUTPUT_CHARS {
        return Some(trimmed.to_string());
    }
    let truncated: String = trimmed.chars().take(MAX_RAW_OUTPUT_CHARS).collect();
    Some(format!("{truncated}..."))
}

/// Mengklasifikasikan output `yt-dlp -U` menjadi outcome dan pesan ramah berbahasa Indonesia.
pub fn classify_update_output(
    exit_success: bool,
    combined_output: &str,
    previous_version: Option<&str>,
    new_version: Option<&str>,
    recommended_command: &str,
) -> (bool, YtDlpUpdateOutcome, String) {
    let lower = combined_output.to_ascii_lowercase();

    // Deteksi khusus saat yt-dlp dipasang via pip/homebrew/apt/winget/package manager
    // (yt-dlp biasanya mencetak pesan "You installed yt-dlp with ..." dan menolak self-update).
    if lower.contains("installed yt-dlp with")
        || lower.contains("package manager")
        || lower.contains("use that to update")
        || lower.contains("self-update is disabled")
        || lower.contains("cannot self-update")
        || lower.contains("cannot update")
    {
        return (
            false,
            YtDlpUpdateOutcome::ManagedExternally,
            format!(
                "yt-dlp di sistem ini dikelola oleh package manager. Jalankan perintah berikut di terminal: {recommended_command}"
            ),
        );
    }

    if exit_success
        && (lower.contains("is up to date")
            || lower.contains("already up to date")
            || lower.contains("up-to-date"))
    {
        let version_label = new_version
            .or(previous_version)
            .map(|v| format!(" (v{v})"))
            .unwrap_or_default();
        return (
            true,
            YtDlpUpdateOutcome::UpToDate,
            format!("yt-dlp sudah menggunakan versi terbaru{version_label}."),
        );
    }

    if exit_success
        && (lower.contains("updated yt-dlp")
            || lower.contains("updating to")
            || lower.contains("restarting yt-dlp")
            || (previous_version.is_some()
                && new_version.is_some()
                && previous_version != new_version))
    {
        let version_note = match (previous_version, new_version) {
            (Some(old), Some(new)) if old != new => format!(" dari v{old} ke v{new}"),
            (_, Some(new)) => format!(" ke v{new}"),
            _ => String::new(),
        };
        return (
            true,
            YtDlpUpdateOutcome::Updated,
            format!("yt-dlp berhasil diperbarui{version_note}!"),
        );
    }

    if exit_success {
        return (
            true,
            YtDlpUpdateOutcome::UpToDate,
            "Pemeriksaan pembaruan yt-dlp selesai tanpa perubahan.".to_string(),
        );
    }

    (
        false,
        YtDlpUpdateOutcome::Failed,
        format!(
            "Pembaruan otomatis yt-dlp gagal. Periksa koneksi internet atau jalankan manual: {recommended_command}"
        ),
    )
}

async fn run_command_capture(
    binary: &Path,
    args: &[&str],
    timeout_secs: u64,
) -> Result<std::process::Output, String> {
    let mut attempt = 0u32;
    loop {
        let mut cmd = Command::new(binary);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if let Some(path_env) = crate::core::dependencies::augmented_process_path() {
            cmd.env("PATH", path_env);
        }

        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let fut = cmd.output();
        match timeout(Duration::from_secs(timeout_secs), fut).await {
            Ok(Ok(output)) => return Ok(output),
            Ok(Err(err)) if err.raw_os_error() == Some(26) && attempt < 4 => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(20 * u64::from(attempt))).await;
            }
            Ok(Err(err)) => return Err(err.to_string()),
            Err(_) => return Err("TIMEOUT".to_string()),
        }
    }
}

/// Menjalankan pembaruan `yt-dlp -U` memakai binary tertentu (dipisahkan agar dapat diuji dengan mock).
pub async fn run_ytdlp_update_with_binary(
    binary: Option<&Path>,
    previous_version: Option<String>,
    recommended_command: String,
    timeout_secs: u64,
) -> YtDlpUpdateActionResult {
    let Some(binary_path) = binary else {
        return YtDlpUpdateActionResult {
            ok: false,
            outcome: YtDlpUpdateOutcome::NotInstalled,
            previous_version,
            new_version: None,
            recommended_command,
            message:
                "Binary yt-dlp tidak ditemukan di PATH. Pasang yt-dlp terlebih dahulu lewat panduan Dependency Doctor."
                    .to_string(),
            raw_output: None,
        };
    };

    let output = match run_command_capture(binary_path, &["-U"], timeout_secs).await {
        Ok(out) => out,
        Err(err) if err == "TIMEOUT" => {
            return YtDlpUpdateActionResult {
                ok: false,
                outcome: YtDlpUpdateOutcome::TimedOut,
                previous_version: previous_version.clone(),
                new_version: previous_version,
                recommended_command: recommended_command.clone(),
                message: format!(
                    "Pembaruan yt-dlp melebihi batas waktu ({timeout_secs} detik). Coba jalankan manual di terminal: {recommended_command}"
                ),
                raw_output: None,
            };
        }
        Err(err) => {
            return YtDlpUpdateActionResult {
                ok: false,
                outcome: YtDlpUpdateOutcome::Failed,
                previous_version: previous_version.clone(),
                new_version: previous_version,
                recommended_command: recommended_command.clone(),
                message: format!(
                    "Gagal menjalankan yt-dlp -U: {err}. Coba jalankan manual: {recommended_command}"
                ),
                raw_output: truncate_output(&err),
            };
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = match (stdout.trim().is_empty(), stderr.trim().is_empty()) {
        (false, false) => format!("{}\n{}", stdout.trim(), stderr.trim()),
        (false, true) => stdout.trim().to_string(),
        (true, false) => stderr.trim().to_string(),
        (true, true) => String::new(),
    };

    let probed_version = match run_command_capture(binary_path, &["--version"], 10).await {
        Ok(ver_out) if ver_out.status.success() => {
            let ver_text = String::from_utf8_lossy(&ver_out.stdout);
            parse_yt_dlp_version(&ver_text).or_else(|| previous_version.clone())
        }
        _ => previous_version.clone(),
    };

    let (ok, outcome, message) = classify_update_output(
        output.status.success(),
        &combined,
        previous_version.as_deref(),
        probed_version.as_deref(),
        &recommended_command,
    );

    YtDlpUpdateActionResult {
        ok,
        outcome,
        previous_version,
        new_version: probed_version,
        recommended_command,
        message,
        raw_output: truncate_output(&combined),
    }
}

/// Menjalankan pembaruan `yt-dlp` menggunakan binary yang terdeteksi di sistem pengguna.
pub async fn run_current_ytdlp_update() -> YtDlpUpdateActionResult {
    let status = check_current_ytdlp_status();
    let binary: Option<PathBuf> = status
        .binary_path
        .as_deref()
        .map(PathBuf::from)
        .or_else(|| find_binary_in_path(YT_DLP_BINARY));

    run_ytdlp_update_with_binary(
        binary.as_deref(),
        status.current_version,
        status.recommended_command,
        YTDLP_UPDATE_TIMEOUT_SECS,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static UPDATER_TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    struct TempUpdaterGuard {
        dir: PathBuf,
    }

    impl TempUpdaterGuard {
        fn new(prefix: &str) -> Self {
            let seq = UPDATER_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = env::temp_dir().join(format!(
                "simpan_updater_test_{prefix}_{}_{}",
                std::process::id(),
                seq
            ));
            fs::create_dir_all(&dir).expect("create temp updater dir");
            Self { dir }
        }
    }

    impl Drop for TempUpdaterGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn write_mock_ytdlp(
        dir: &Path,
        name: &str,
        update_output: &str,
        update_exit_code: i32,
        version_output: &str,
    ) -> PathBuf {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let file_path = dir.join(name);
            {
                let mut f = fs::File::create(&file_path).expect("create mock yt-dlp");
                writeln!(f, "#!/bin/sh").expect("shebang");
                writeln!(f, "if [ \"$1\" = \"--version\" ]; then").expect("if");
                writeln!(f, "  printf '%s\\n' '{}'", version_output).expect("ver");
                writeln!(f, "  exit 0").expect("exit 0");
                writeln!(f, "fi").expect("fi");
                writeln!(f, "printf '%s\\n' '{}'", update_output).expect("out");
                writeln!(f, "exit {update_exit_code}").expect("exit");
                f.sync_all().expect("sync");
            }
            let mut perms = fs::metadata(&file_path).expect("meta").permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&file_path, perms).expect("chmod");
            file_path
        }

        #[cfg(windows)]
        {
            let file_path = dir.join(format!("{name}.cmd"));
            {
                let mut f = fs::File::create(&file_path).expect("create mock yt-dlp cmd");
                writeln!(f, "@echo off").expect("echo off");
                writeln!(f, "if \"%~1\"==\"--version\" (").expect("if");
                writeln!(f, "  echo {version_output}").expect("ver");
                writeln!(f, "  exit /b 0").expect("exit 0");
                writeln!(f, ")").expect("endif");
                writeln!(f, "echo {update_output}").expect("out");
                writeln!(f, "exit /b {update_exit_code}").expect("exit");
                f.sync_all().expect("sync");
            }
            file_path
        }
    }

    #[test]
    fn parse_ytdlp_calver_handles_standard_patch_and_invalid_versions() {
        assert_eq!(
            parse_ytdlp_calver("2026.03.17"),
            Some(YtDlpCalVer {
                year: 2026,
                month: 3,
                day: 17,
                patch: None
            })
        );
        assert_eq!(
            parse_ytdlp_calver("v2026.02.28.232812"),
            Some(YtDlpCalVer {
                year: 2026,
                month: 2,
                day: 28,
                patch: Some(232_812)
            })
        );
        // 2024 adalah tahun kabisat -> 29 Feb valid; 2025 bukan kabisat -> invalid
        assert!(parse_ytdlp_calver("2024.02.29").is_some());
        assert_eq!(parse_ytdlp_calver("2025.02.29"), None);
        assert_eq!(parse_ytdlp_calver("2026.13.01"), None);
        assert_eq!(parse_ytdlp_calver("nightly-git-abc"), None);
        assert_eq!(parse_ytdlp_calver(""), None);
    }

    #[test]
    fn evaluate_ytdlp_status_classifies_current_aging_outdated_unknown_and_missing() {
        let ref_day = days_from_civil(2026, 12, 24);

        let current_dep = DependencyStatus {
            name: YT_DLP_BINARY.to_string(),
            installed: true,
            version: Some("2026.12.01".to_string()),
            path: Some("C:/Tools/yt-dlp.exe".to_string()),
        };
        let current = evaluate_ytdlp_status(&current_dep, ref_day, "windows");
        assert_eq!(current.freshness, YtDlpFreshness::Current);
        assert_eq!(current.age_days, Some(23));
        assert!(!current.is_outdated);
        assert!(!current.needs_attention);
        assert!(current.can_self_update);
        assert_eq!(current.recommended_command, "yt-dlp -U");

        // 60 hari -> Aging
        let aging_dep = DependencyStatus {
            version: Some("2026.10.25".to_string()),
            ..current_dep.clone()
        };
        let aging = evaluate_ytdlp_status(&aging_dep, ref_day, "windows");
        assert_eq!(aging.freshness, YtDlpFreshness::Aging);
        assert_eq!(aging.age_days, Some(60));
        assert!(!aging.is_outdated);
        assert!(aging.needs_attention);

        // 150+ hari -> Outdated
        let outdated_dep = DependencyStatus {
            version: Some("2026.07.01".to_string()),
            ..current_dep.clone()
        };
        let outdated = evaluate_ytdlp_status(&outdated_dep, ref_day, "windows");
        assert_eq!(outdated.freshness, YtDlpFreshness::Outdated);
        assert!(outdated.age_days.unwrap_or(0) > YTDLP_OUTDATED_THRESHOLD_DAYS);
        assert!(outdated.is_outdated);
        assert!(outdated.needs_attention);

        // Versi lebih baru dari jam sistem (skew) -> clamp ke 0 hari & Current
        let future_dep = DependencyStatus {
            version: Some("2026.12.31".to_string()),
            ..current_dep.clone()
        };
        let future = evaluate_ytdlp_status(&future_dep, ref_day, "windows");
        assert_eq!(future.freshness, YtDlpFreshness::Current);
        assert_eq!(future.age_days, Some(0));

        // Build non-CalVer -> Unknown
        let unknown_dep = DependencyStatus {
            version: Some("custom-dev-build".to_string()),
            ..current_dep
        };
        let unknown = evaluate_ytdlp_status(&unknown_dep, ref_day, "linux");
        assert_eq!(unknown.freshness, YtDlpFreshness::Unknown);
        assert_eq!(unknown.age_days, None);

        // Belum terpasang -> NotInstalled
        let missing_dep = DependencyStatus {
            name: YT_DLP_BINARY.to_string(),
            installed: false,
            version: None,
            path: None,
        };
        let missing = evaluate_ytdlp_status(&missing_dep, ref_day, "macos");
        assert_eq!(missing.freshness, YtDlpFreshness::NotInstalled);
        assert!(missing.needs_attention);
        assert!(!missing.can_self_update);
        assert_eq!(missing.recommended_command, "brew install yt-dlp");
    }

    #[test]
    fn detect_install_method_maps_common_package_managers_and_commands() {
        assert_eq!(
            detect_install_method(Some("/opt/homebrew/bin/yt-dlp"), "macos"),
            YtDlpInstallMethod::Homebrew
        );
        assert_eq!(
            recommended_update_command(YtDlpInstallMethod::Homebrew, "macos"),
            "brew upgrade yt-dlp"
        );

        assert_eq!(
            detect_install_method(
                Some("C:\\Users\\demo\\AppData\\Local\\Microsoft\\WinGet\\Links\\yt-dlp.exe"),
                "windows"
            ),
            YtDlpInstallMethod::Winget
        );
        assert_eq!(
            recommended_update_command(YtDlpInstallMethod::Winget, "windows"),
            "winget upgrade yt-dlp.yt-dlp"
        );

        assert_eq!(
            detect_install_method(
                Some("/home/user/.local/pipx/venvs/yt-dlp/bin/yt-dlp"),
                "linux"
            ),
            YtDlpInstallMethod::Pipx
        );
        assert_eq!(
            detect_install_method(Some("C:\\Users\\demo\\scoop\\shims\\yt-dlp.exe"), "windows"),
            YtDlpInstallMethod::Scoop
        );
        assert_eq!(
            detect_install_method(Some("/usr/bin/yt-dlp"), "linux"),
            YtDlpInstallMethod::SystemPackage
        );
        assert_eq!(
            detect_install_method(Some("/home/user/.local/bin/yt-dlp"), "linux"),
            YtDlpInstallMethod::Standalone
        );
    }

    #[tokio::test]
    async fn run_ytdlp_update_with_binary_handles_up_to_date_updated_managed_and_missing() {
        let guard = TempUpdaterGuard::new("mock_update");

        // 1. Sudah terbaru
        let up_to_date_bin = write_mock_ytdlp(
            &guard.dir,
            "yt-dlp-uptodate",
            "yt-dlp is up to date (stable@2026.12.20 from yt-dlp/yt-dlp)",
            0,
            "2026.12.20",
        );
        let res_up = run_ytdlp_update_with_binary(
            Some(&up_to_date_bin),
            Some("2026.12.20".to_string()),
            "yt-dlp -U".to_string(),
            10,
        )
        .await;
        assert!(res_up.ok);
        assert_eq!(res_up.outcome, YtDlpUpdateOutcome::UpToDate);
        assert_eq!(res_up.new_version.as_deref(), Some("2026.12.20"));

        // 2. Berhasil diperbarui ke versi baru
        let updated_bin = write_mock_ytdlp(
            &guard.dir,
            "yt-dlp-updated",
            "Updating to stable@2026.12.24 from yt-dlp/yt-dlp... Updated yt-dlp to stable@2026.12.24",
            0,
            "2026.12.24",
        );
        let res_updated = run_ytdlp_update_with_binary(
            Some(&updated_bin),
            Some("2026.07.01".to_string()),
            "yt-dlp -U".to_string(),
            10,
        )
        .await;
        assert!(res_updated.ok);
        assert_eq!(res_updated.outcome, YtDlpUpdateOutcome::Updated);
        assert_eq!(res_updated.previous_version.as_deref(), Some("2026.07.01"));
        assert_eq!(res_updated.new_version.as_deref(), Some("2026.12.24"));

        // 3. Dikelola package manager (pip/homebrew/winget)
        let managed_bin = write_mock_ytdlp(
            &guard.dir,
            "yt-dlp-managed",
            "ERROR: You installed yt-dlp with pip or using the wheel from PyPi; Use that to update",
            1,
            "2026.08.15",
        );
        let res_managed = run_ytdlp_update_with_binary(
            Some(&managed_bin),
            Some("2026.08.15".to_string()),
            "pipx upgrade yt-dlp".to_string(),
            10,
        )
        .await;
        assert!(!res_managed.ok);
        assert_eq!(res_managed.outcome, YtDlpUpdateOutcome::ManagedExternally);
        assert!(res_managed.message.contains("pipx upgrade yt-dlp"));

        // 4. Tidak terpasang
        let res_missing = run_ytdlp_update_with_binary(
            None,
            None,
            "winget install yt-dlp.yt-dlp".to_string(),
            10,
        )
        .await;
        assert!(!res_missing.ok);
        assert_eq!(res_missing.outcome, YtDlpUpdateOutcome::NotInstalled);
    }

    #[test]
    fn classify_update_output_handles_failed_network_error_and_truncates_long_raw_output() {
        let (ok_empty, outcome_empty, msg_empty) = classify_update_output(
            false,
            "",
            Some("2026.07.01"),
            Some("2026.07.01"),
            "yt-dlp -U",
        );
        assert!(!ok_empty);
        assert_eq!(outcome_empty, YtDlpUpdateOutcome::Failed);
        assert!(msg_empty.contains("yt-dlp -U"));

        let (ok_net, outcome_net, msg_net) = classify_update_output(
            false,
            "ERROR: Unable to connect to GitHub API: network unreachable",
            Some("2026.07.01"),
            Some("2026.07.01"),
            "pipx upgrade yt-dlp",
        );
        assert!(!ok_net);
        assert_eq!(outcome_net, YtDlpUpdateOutcome::Failed);
        assert!(msg_net.contains("pipx upgrade yt-dlp"));

        // Truncation raw_output > MAX_RAW_OUTPUT_CHARS (600 karakter)
        assert_eq!(truncate_output("   \n\t "), None);
        let exact = "x".repeat(MAX_RAW_OUTPUT_CHARS);
        assert_eq!(truncate_output(&exact).as_deref(), Some(exact.as_str()));

        let oversized = "a".repeat(MAX_RAW_OUTPUT_CHARS + 42);
        let truncated = truncate_output(&oversized).expect("truncated raw_output");
        assert!(truncated.ends_with("..."));
        assert_eq!(truncated.chars().count(), MAX_RAW_OUTPUT_CHARS + 3);
    }

    #[test]
    fn evaluate_ytdlp_status_handles_installed_with_missing_or_blank_version() {
        let ref_day = days_from_civil(2026, 12, 24);

        for version in [None, Some("   \t  ".to_string())] {
            let dep = DependencyStatus {
                name: YT_DLP_BINARY.to_string(),
                installed: true,
                version,
                path: Some("/home/user/.local/bin/yt-dlp".to_string()),
            };

            let status = evaluate_ytdlp_status(&dep, ref_day, "linux");
            assert!(status.installed);
            assert_eq!(status.current_version, None);
            assert_eq!(status.freshness, YtDlpFreshness::Unknown);
            assert_eq!(status.age_days, None);
            assert!(!status.is_outdated);
            assert!(!status.needs_attention);
            assert!(status.can_self_update);
            assert!(status.summary_message.contains("tidak terbaca"));
        }
    }
}
