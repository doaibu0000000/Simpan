use std::collections::HashMap;
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{OnceLock, RwLock};

use crate::core::models::DependencyStatus;

static BINARY_PATH_CACHE: OnceLock<RwLock<HashMap<String, Option<PathBuf>>>> = OnceLock::new();

fn binary_path_cache() -> &'static RwLock<HashMap<String, Option<PathBuf>>> {
    BINARY_PATH_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Menghapus cache path binary di RAM agar biner yang baru dipasang otomatis langsung terdeteksi.
pub fn invalidate_binary_path_cache() {
    if let Ok(mut guard) = binary_path_cache().write() {
        guard.clear();
    }
}

/// Direktori alat terkelola milik Simpan (tanpa butuh hak Admin/UAC dan terpisah dari folder
/// instalasi utama sehingga ukuran aplikasi di Windows Settings tetap super kecil ~2,3 MB).
pub fn managed_tools_dir() -> PathBuf {
    dirs::config_dir()
        .map(|d| d.join("Simpan").join("tools"))
        .unwrap_or_else(|| env::temp_dir().join("SimpanTools"))
}

/// Direktori pencarian tambahan di luar `PATH` proses saat ini (folder alat terkelola Simpan,
/// WinGet Links, Scoop shims, Homebrew macOS, dan `~/.local/bin` Linux) agar binary yang baru
/// dipasang langsung ditemukan seketika tanpa perlu restart komputer.
pub fn extra_tool_search_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![managed_tools_dir()];

    #[cfg(windows)]
    {
        if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
            dirs.push(
                PathBuf::from(local_app_data)
                    .join("Microsoft")
                    .join("WinGet")
                    .join("Links"),
            );
        }
        if let Some(profile) = env::var_os("USERPROFILE") {
            dirs.push(PathBuf::from(profile).join("scoop").join("shims"));
        }
    }

    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(home) = env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join(".local").join("bin"));
        }
        dirs.push(PathBuf::from("/usr/local/bin"));
    }

    dirs
}

/// Menyusun nilai variabel `PATH` yang diperkaya dengan folder alat terkelola Simpan & WinGet Links
/// sehingga subproses `yt-dlp` otomatis selalu menemukan `ffmpeg` / `ffprobe` yang terpasang lokal.
pub fn augmented_process_path() -> Option<OsString> {
    let mut dirs: Vec<PathBuf> = extra_tool_search_dirs()
        .into_iter()
        .filter(|d| d.is_dir())
        .collect();

    if let Some(existing) = env::var_os("PATH") {
        for dir in env::split_paths(&existing) {
            if !dirs.iter().any(|seen| seen == &dir) {
                dirs.push(dir);
            }
        }
    }

    env::join_paths(dirs).ok()
}

/// Mengambil path binary dari cache RAM (~0 ms) atau memindai `PATH` bila belum di-cache.
/// Cache otomatis disegarkan setiap kali `check_all_dependencies()` dipanggil.
pub fn cached_binary_in_path(binary_name: &str) -> Option<PathBuf> {
    if let Ok(guard) = binary_path_cache().read() {
        if let Some(entry) = guard.get(binary_name) {
            return entry.clone();
        }
    }
    let resolved = find_binary_in_path(binary_name);
    if let Ok(mut guard) = binary_path_cache().write() {
        guard.insert(binary_name.to_string(), resolved.clone());
    }
    resolved
}

/// Nama binary standar untuk `yt-dlp`.
pub const YT_DLP_BINARY: &str = "yt-dlp";

/// Nama binary standar untuk `ffmpeg`.
pub const FFMPEG_BINARY: &str = "ffmpeg";

/// Flag Windows agar proses CLI tidak memunculkan jendela konsol sesaat.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Memeriksa seluruh dependensi eksternal utama Simpan (`yt-dlp` dan `ffmpeg`).
pub fn check_all_dependencies() -> Vec<DependencyStatus> {
    #[cfg(target_os = "android")]
    {
        vec![
            DependencyStatus {
                name: "Simpan Rust Engine".to_string(),
                installed: true,
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
                path: Some("built-in".to_string()),
            },
            DependencyStatus {
                name: "Android MediaMuxer".to_string(),
                installed: true,
                version: Some("libmediandk".to_string()),
                path: Some("/system/lib64/libmediandk.so".to_string()),
            },
        ]
    }
    #[cfg(not(target_os = "android"))]
    {
        let yt = detect_yt_dlp();
        let ff = detect_ffmpeg();
        if let Ok(mut guard) = binary_path_cache().write() {
            guard.insert(
                YT_DLP_BINARY.to_string(),
                yt.path.as_deref().map(PathBuf::from),
            );
            guard.insert(
                FFMPEG_BINARY.to_string(),
                ff.path.as_deref().map(PathBuf::from),
            );
        }
        vec![yt, ff]
    }
}

/// Mendeteksi keberadaan, path, dan versi `yt-dlp` di sistem.
pub fn detect_yt_dlp() -> DependencyStatus {
    detect_binary(YT_DLP_BINARY, "--version", parse_yt_dlp_version)
}

/// Mendeteksi keberadaan, path, dan versi `ffmpeg` di sistem.
pub fn detect_ffmpeg() -> DependencyStatus {
    detect_binary(FFMPEG_BINARY, "-version", parse_ffmpeg_version)
}

/// Mendeteksi sebuah binary eksternal berdasarkan nama perintah di `PATH` dan argumen versi.
pub fn detect_binary(
    name: &str,
    version_arg: &str,
    version_parser: fn(&str) -> Option<String>,
) -> DependencyStatus {
    if let Some(resolved_path) = find_binary_in_path(name) {
        return probe_binary_at_path(name, &resolved_path, version_arg, version_parser);
    }

    // Fallback: coba jalankan langsung lewat OS loader jika tersedia di luar pencarian PATH manual.
    match run_version_command(Path::new(name), version_arg) {
        Some(output) => DependencyStatus {
            name: name.to_string(),
            installed: true,
            version: version_parser(&output),
            path: None,
        },
        None => DependencyStatus {
            name: name.to_string(),
            installed: false,
            version: None,
            path: None,
        },
    }
}

/// Mencari lokasi binary yang dapat dieksekusi pada `PATH` sistem maupun folder terkelola Simpan.
pub fn find_binary_in_path(binary_name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .map(|p| env::split_paths(&p).collect())
        .unwrap_or_default();
    for extra in extra_tool_search_dirs() {
        if !dirs.iter().any(|seen| seen == &extra) {
            dirs.push(extra);
        }
    }
    let pathext = env::var_os("PATHEXT");
    find_binary_in_dirs(binary_name, &dirs, pathext.as_deref())
}

/// Mencari binary di daftar direktori tertentu (terpisah agar deterministik saat pengujian).
pub fn find_binary_in_dirs(
    binary_name: &str,
    dirs: &[PathBuf],
    pathext: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if binary_name.trim().is_empty() {
        return None;
    }

    let candidates = candidate_filenames(binary_name, pathext);

    for dir in dirs {
        for filename in &candidates {
            let candidate = dir.join(filename);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

/// Mem-parsing versi dari output `yt-dlp --version` (contoh: `2026.03.17`).
pub fn parse_yt_dlp_version(output: &str) -> Option<String> {
    output
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToString::to_string)
}

/// Mem-parsing versi dari output `ffmpeg -version`.
///
/// Contoh baris pertama:
/// - `ffmpeg version 8.0.1-3ubuntu2 Copyright (c) 2000-2025 the FFmpeg developers`
/// - `ffmpeg version 7.1-essentials_build-www.gyan.dev Copyright (c) ...`
/// - `ffmpeg version N-118200-g1234567890 Copyright (c) ...`
pub fn parse_ffmpeg_version(output: &str) -> Option<String> {
    let first_line = output
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let lower = first_line.to_ascii_lowercase();

    if let Some(idx) = lower.find("ffmpeg version ") {
        let rest = &first_line[idx + "ffmpeg version ".len()..];
        if let Some(token) = rest.split_whitespace().next() {
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }

    if let Some(idx) = lower.find("version ") {
        let rest = &first_line[idx + "version ".len()..];
        if let Some(token) = rest.split_whitespace().next() {
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }

    Some(first_line.to_string())
}

fn probe_binary_at_path(
    name: &str,
    path: &Path,
    version_arg: &str,
    version_parser: fn(&str) -> Option<String>,
) -> DependencyStatus {
    let path_str = path.to_string_lossy().into_owned();

    match run_version_command(path, version_arg) {
        Some(output) => DependencyStatus {
            name: name.to_string(),
            installed: true,
            version: version_parser(&output),
            path: Some(path_str),
        },
        None => DependencyStatus {
            name: name.to_string(),
            installed: false,
            version: None,
            path: Some(path_str),
        },
    }
}

fn run_version_command(program: &Path, version_arg: &str) -> Option<String> {
    let mut output = None;

    // Pada Linux multi-thread (mis. `cargo test` paralel), eksekusi script yang baru ditulis
    // dapat sesekali mengembalikan ETXTBSY (os error 26) sesaat saat thread lain memanggil fork().
    for attempt in 0..5 {
        let mut command = Command::new(program);
        command
            .arg(version_arg)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        match command.output() {
            Ok(res) => {
                output = Some(res);
                break;
            }
            Err(err) if err.raw_os_error() == Some(26) && attempt < 4 => {
                std::thread::sleep(std::time::Duration::from_millis(15 * (attempt + 1) as u64));
            }
            Err(_) => return None,
        }
    }

    let output = output?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !stdout.is_empty() {
        return Some(stdout);
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !stderr.is_empty() {
        return Some(stderr);
    }

    Some(String::new())
}

fn candidate_filenames(binary_name: &str, pathext: Option<&std::ffi::OsStr>) -> Vec<OsString> {
    #[cfg(windows)]
    {
        let mut names = vec![OsString::from(binary_name)];
        let has_extension = Path::new(binary_name).extension().is_some();

        if !has_extension {
            let exts_raw = pathext
                .map(|v| v.to_string_lossy().into_owned())
                .unwrap_or_else(|| ".EXE;.CMD;.BAT;.COM".to_string());

            for ext in exts_raw.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                let normalized_ext = if ext.starts_with('.') {
                    ext.to_ascii_lowercase()
                } else {
                    format!(".{}", ext.to_ascii_lowercase())
                };
                names.push(OsString::from(format!("{binary_name}{normalized_ext}")));
            }
        }

        names
    }

    #[cfg(not(windows))]
    {
        let _ = pathext;
        vec![OsString::from(binary_name)]
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && (metadata.permissions().mode() & 0o111 != 0)
    }

    #[cfg(not(unix))]
    {
        metadata.is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = env::temp_dir().join(format!(
                "simpan_dep_test_{prefix}_{}_{}",
                std::process::id(),
                id
            ));
            fs::create_dir_all(&dir).expect("create temp test dir");
            Self { path: dir }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        #[cfg(unix)]
        fn join_file(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_mock_executable(dir: &Path, name: &str, output_line: &str) -> PathBuf {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let file_path = dir.join(name);
            {
                let mut file = fs::File::create(&file_path).expect("create mock script");
                writeln!(file, "#!/bin/sh").expect("write shebang");
                writeln!(file, "printf '%s\\n' '{}'", output_line).expect("write body");
                file.sync_all().expect("sync mock script");
            }
            let mut perms = fs::metadata(&file_path).expect("metadata").permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&file_path, perms).expect("chmod +x");
            file_path
        }

        #[cfg(windows)]
        {
            let file_path = dir.join(format!("{name}.cmd"));
            {
                let mut file = fs::File::create(&file_path).expect("create mock cmd");
                writeln!(file, "@echo off").expect("write header");
                writeln!(file, "echo {output_line}").expect("write body");
                file.sync_all().expect("sync mock cmd");
            }
            file_path
        }
    }

    #[test]
    fn parse_yt_dlp_version_extracts_trimmed_first_line() {
        assert_eq!(
            parse_yt_dlp_version("2026.03.17\n"),
            Some("2026.03.17".to_string())
        );
        assert_eq!(
            parse_yt_dlp_version("  2025.12.08 \r\nextra info"),
            Some("2025.12.08".to_string())
        );
    }

    #[test]
    fn parse_yt_dlp_version_returns_none_for_empty_output() {
        assert_eq!(parse_yt_dlp_version(""), None);
        assert_eq!(parse_yt_dlp_version("   \n\t  \r\n"), None);
    }

    #[test]
    fn parse_ffmpeg_version_extracts_standard_and_platform_builds() {
        let ubuntu = "ffmpeg version 8.0.1-3ubuntu2 Copyright (c) 2000-2025 the FFmpeg developers\nbuilt with gcc 15";
        assert_eq!(
            parse_ffmpeg_version(ubuntu),
            Some("8.0.1-3ubuntu2".to_string())
        );

        let windows_gyan = "ffmpeg version 7.1-essentials_build-www.gyan.dev Copyright (c) 2000-2024 the FFmpeg developers";
        assert_eq!(
            parse_ffmpeg_version(windows_gyan),
            Some("7.1-essentials_build-www.gyan.dev".to_string())
        );

        let git_build =
            "ffmpeg version N-118200-g1234567890 Copyright (c) 2000-2025 the FFmpeg developers";
        assert_eq!(
            parse_ffmpeg_version(git_build),
            Some("N-118200-g1234567890".to_string())
        );

        let homebrew = "ffmpeg version 7.1.1\r\n";
        assert_eq!(parse_ffmpeg_version(homebrew), Some("7.1.1".to_string()));
    }

    #[test]
    fn parse_ffmpeg_version_handles_empty_and_fallback_lines() {
        assert_eq!(parse_ffmpeg_version("   \n  "), None);
        assert_eq!(
            parse_ffmpeg_version("custom-ffmpeg version 6.2.0 build"),
            Some("6.2.0".to_string())
        );
        assert_eq!(
            parse_ffmpeg_version("custom-build-without-prefix"),
            Some("custom-build-without-prefix".to_string())
        );
    }

    #[test]
    fn detect_binary_returns_not_installed_for_missing_command() {
        let missing = "simpan-definitely-missing-binary-99999";
        let status = detect_binary(missing, "--version", parse_yt_dlp_version);

        assert_eq!(status.name, missing);
        assert!(!status.installed);
        assert_eq!(status.version, None);
        assert_eq!(status.path, None);
    }

    #[test]
    fn find_binary_in_dirs_locates_executable_and_skips_directories() {
        let dir_first = TempDirGuard::new("first");
        let dir_second = TempDirGuard::new("second");

        // Direktori dengan nama sama tidak boleh dianggap sebagai binary.
        fs::create_dir(dir_first.path().join("mock-yt-dlp")).expect("create conflicting dir");

        let expected = write_mock_executable(dir_second.path(), "mock-yt-dlp", "2026.03.17");
        let dirs = vec![
            dir_first.path().to_path_buf(),
            dir_second.path().to_path_buf(),
        ];

        let found = find_binary_in_dirs("mock-yt-dlp", &dirs, None);
        assert_eq!(found, Some(expected));
        assert_eq!(find_binary_in_dirs("", &dirs, None), None);
    }

    #[cfg(unix)]
    #[test]
    fn find_binary_in_dirs_skips_non_executable_files_on_unix() {
        let dir = TempDirGuard::new("nonexec");
        let file_path = dir.join_file("plain-tool");
        fs::write(&file_path, "not executable").expect("write non-exec file");

        let found = find_binary_in_dirs("plain-tool", &[dir.path().to_path_buf()], None);
        assert_eq!(found, None);
    }

    #[test]
    fn probe_binary_at_path_marks_failing_binary_as_not_installed() {
        let dir = TempDirGuard::new("failing");

        #[cfg(unix)]
        let failing_path = {
            use std::os::unix::fs::PermissionsExt;

            let file_path = dir.path().join("broken-tool");
            {
                let mut file = fs::File::create(&file_path).expect("create failing script");
                writeln!(file, "#!/bin/sh\nexit 1").expect("write failing script");
                file.sync_all().expect("sync failing script");
            }
            let mut perms = fs::metadata(&file_path).expect("metadata").permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&file_path, perms).expect("chmod +x");
            file_path
        };

        #[cfg(windows)]
        let failing_path = {
            let file_path = dir.path().join("broken-tool.cmd");
            {
                let mut file = fs::File::create(&file_path).expect("create failing cmd");
                writeln!(file, "@echo off\r\nexit /b 1").expect("write failing cmd");
                file.sync_all().expect("sync failing cmd");
            }
            file_path
        };

        let status = probe_binary_at_path(
            "broken-tool",
            &failing_path,
            "--version",
            parse_yt_dlp_version,
        );
        assert_eq!(status.name, "broken-tool");
        assert!(!status.installed);
        assert_eq!(status.version, None);
        assert_eq!(
            status.path.as_deref(),
            Some(failing_path.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn probe_binary_at_path_runs_mock_binaries_and_parses_versions() {
        let dir = TempDirGuard::new("probe");

        let ytdlp_path = write_mock_executable(dir.path(), "yt-dlp", "2026.03.17");
        let ytdlp_status = probe_binary_at_path(
            YT_DLP_BINARY,
            &ytdlp_path,
            "--version",
            parse_yt_dlp_version,
        );
        assert_eq!(ytdlp_status.name, YT_DLP_BINARY);
        assert!(ytdlp_status.installed);
        assert_eq!(ytdlp_status.version.as_deref(), Some("2026.03.17"));
        assert_eq!(
            ytdlp_status.path.as_deref(),
            Some(ytdlp_path.to_string_lossy().as_ref())
        );

        let ffmpeg_path = write_mock_executable(
            dir.path(),
            "ffmpeg",
            "ffmpeg version 8.0.1-3ubuntu2 Copyright (c) 2000-2025 the FFmpeg developers",
        );
        let ffmpeg_status = probe_binary_at_path(
            FFMPEG_BINARY,
            &ffmpeg_path,
            "-version",
            parse_ffmpeg_version,
        );
        assert_eq!(ffmpeg_status.name, FFMPEG_BINARY);
        assert!(ffmpeg_status.installed);
        assert_eq!(ffmpeg_status.version.as_deref(), Some("8.0.1-3ubuntu2"));
        assert_eq!(
            ffmpeg_status.path.as_deref(),
            Some(ffmpeg_path.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn check_all_dependencies_returns_expected_entries_and_serializes() {
        let statuses = check_all_dependencies();
        assert_eq!(statuses.len(), 2);
        assert_eq!(statuses[0].name, YT_DLP_BINARY);
        assert_eq!(statuses[1].name, FFMPEG_BINARY);

        for status in &statuses {
            if status.installed {
                assert!(status.version.is_some());
            }
        }

        let json = serde_json::to_string(&statuses).expect("serialize DependencyStatus list");
        let parsed: Vec<DependencyStatus> =
            serde_json::from_str(&json).expect("deserialize DependencyStatus list");
        assert_eq!(parsed, statuses);
    }
}
